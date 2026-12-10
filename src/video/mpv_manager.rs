use super::indexed_mkv::IndexedMkv;
use super::recording_duration::RecordingDuration;
use super::render_context::{GpuRenderContext, MpvError};
use crate::chapters::SeekStart;
use crate::config::AppConfig;
use libmpv2::{Mpv, events::Event};
use std::cell::Cell;
use std::ffi::{CStr, c_void};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const INIT_W: u32 = 1920;
const INIT_H: u32 = 1080;

enum Command {
    Load(String),
    Close,
    Seek(f64, SeekKind),
    Pause(bool),
    TogglePause,
    Volume(u32),
    Mute(bool),
    FrameStep,
    FrameBackStep,
}

enum SeekKind {
    Exact,
    Keyframes,
    Relative,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Playback {
    revision: u64,
    position: Option<f64>,
    dimensions: Option<(u32, u32)>,
    duration: f64,
    loaded: bool,
    playing: bool,
    seekable: bool,
    seeking: bool,
    muted: bool,
    volume: u32,
}

type Request = (Command, u64, Option<f64>);

pub struct MpvManager {
    // Keep mpv alive until the OpenGL render context is freed.
    render_ctx: GpuRenderContext,
    _mpv: Arc<Mpv>,
    commands: Sender<Request>,
    snapshot: Arc<Mutex<Playback>>,
    revision: Cell<u64>,

    pub marker_time: f64,
    pub duration: f64,
    pub current_time: f64,
    pub seek_start: SeekStart,

    pub is_loaded: bool,
    pub is_playing: bool,
    pub is_muted: bool,
    pub volume: u32,
}

impl MpvManager {
    pub fn new(
        get_proc_address: &dyn Fn(&CStr) -> *const c_void,
        config: &AppConfig,
        egui_ctx: egui::Context,
    ) -> Result<Self, MpvError> {
        let mpv = Arc::new(
            Mpv::with_initializer(|init| {
                init.set_property("vo", "libmpv")?;
                init.set_property("hwdec", "no")?;
                init.set_property("volume-max", "100")?;
                init.set_property("keep-open", "yes")?;
                init.set_property("video-timing-offset", 0.005_f64)?;
                Ok(())
            })
            .expect("mpv initialize failed"),
        );

        let render_ctx =
            GpuRenderContext::new(&mpv, egui_ctx.clone(), get_proc_address, INIT_W, INIT_H)?;
        let (commands, requests) = mpsc::channel();
        let snapshot = Arc::new(Mutex::new(Playback {
            volume: config.volume,
            ..Playback::default()
        }));
        let worker_mpv = Arc::clone(&mpv);
        let worker_snapshot = Arc::clone(&snapshot);
        let initial_volume = config.volume;
        std::thread::spawn(move || {
            worker_mpv
                .set_property("volume", ui_to_mpv_vol(initial_volume))
                .ok();
            PlaybackWorker {
                mpv: &worker_mpv,
                recording: None,
                indexed_mkv: IndexedMkv::default(),
                awaiting_restart: false,
                opening: false,
                back_step: None,
                revision: 0,
            }
            .run(requests, worker_snapshot, egui_ctx);
        });

        Ok(Self {
            render_ctx,
            _mpv: mpv,
            commands,
            snapshot,
            revision: Cell::new(0),
            marker_time: 0.0,
            duration: 0.0,
            current_time: 0.0,
            seek_start: SeekStart::default(),
            is_loaded: false,
            is_playing: false,
            is_muted: false,
            volume: config.volume,
        })
    }

    fn send(&self, command: Command) {
        self.revision.set(self.revision.get() + 1);
        let _ = self
            .commands
            .send((command, self.revision.get(), self.range_start()));
    }

    fn reset_media(&mut self) {
        self.seek_start = SeekStart::default();
        self.is_loaded = false;
        self.current_time = 0.0;
        self.duration = 0.0;
    }

    pub fn load_file(&mut self, path: &str) {
        if !path.is_empty() {
            self.reset_media();
            self.send(Command::Load(path.to_owned()));
        }
    }

    pub fn close_file(&mut self) {
        self.reset_media();
        self.send(Command::Close);
    }

    pub fn range_start(&self) -> Option<f64> {
        self.seek_start.active().map(|anchor| anchor.seconds())
    }

    pub fn valid_position(&self) -> Option<f64> {
        // Invalidate the cached position immediately when a new seek is queued,
        // even if the worker has not received that seek yet.
        let state = *self.snapshot.lock().unwrap();
        if self.is_loaded
            && state.revision == self.revision.get()
            && state.loaded
            && state.seekable
            && !state.seeking
        {
            state.position
        } else {
            None
        }
    }

    pub fn seek(&self, seconds: f64) {
        self.send(Command::Seek(seconds, SeekKind::Relative));
    }

    pub fn seek_absolute(&self, seconds: f64) {
        self.send(Command::Seek(seconds, SeekKind::Exact));
    }

    pub fn seek_keyframes(&self, seconds: f64) {
        self.send(Command::Seek(seconds, SeekKind::Keyframes));
    }

    pub fn seek_start(&self) {
        self.seek_absolute(0.0);
    }

    pub fn seek_end(&self) {
        if self.duration > 0.0 {
            self.seek_absolute(self.duration - 0.1);
        }
    }

    pub fn toggle_pause(&self) {
        self.send(Command::TogglePause);
    }

    pub fn set_pause(&self, pause: bool) {
        self.send(Command::Pause(pause));
    }

    pub fn set_volume(&mut self, volume: u32) {
        self.volume = volume.min(100);
        self.send(Command::Volume(volume));
    }

    pub fn toggle_mute(&mut self) {
        self.set_mute(!self.is_muted);
    }

    pub fn frame_step(&self) {
        self.send(Command::FrameStep);
    }

    pub fn frame_back_step(&self) {
        self.send(Command::FrameBackStep);
    }

    pub fn set_mute(&mut self, muted: bool) {
        self.is_muted = muted;
        self.send(Command::Mute(muted));
    }

    pub fn video_size(&self) -> egui::Vec2 {
        egui::vec2(self.render_ctx.width as f32, self.render_ctx.height as f32)
    }

    pub fn update_frame(&mut self) {
        let state = *self.snapshot.lock().unwrap();
        let current = state.revision == self.revision.get();
        if current {
            self.is_loaded = state.loaded;
            self.current_time = state.position.unwrap_or(0.0);
            self.duration = state.duration;
            self.is_playing = state.playing;
            self.is_muted = state.muted;
            self.volume = state.volume;
        }
        self.render_ctx
            .render_frame(state.dimensions, current && state.playing && !state.seeking);
    }

    pub fn video_texture_id(&self) -> u32 {
        if self.is_loaded {
            self.render_ctx.fbo_tex
        } else {
            0
        }
    }
}

struct PlaybackWorker<'a> {
    mpv: &'a Mpv,
    recording: Option<RecordingDuration>,
    indexed_mkv: IndexedMkv,
    awaiting_restart: bool,
    opening: bool,
    back_step: Option<(f64, f64)>,
    revision: u64,
}

impl PlaybackWorker<'_> {
    fn run(
        &mut self,
        requests: Receiver<Request>,
        snapshot: Arc<Mutex<Playback>>,
        ctx: egui::Context,
    ) {
        let mut last_report = None;
        let mut wait = Duration::from_millis(100);
        loop {
            let request = requests.recv_timeout(wait);
            let started = Instant::now();
            self.collect_events();
            match request {
                Ok((command, revision, boundary)) => {
                    self.revision = revision;
                    self.handle(command, boundary);
                    self.collect_events();
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            let state = self.read_state();
            let mut shared = snapshot.lock().unwrap();
            let changed = *shared != state;
            *shared = state;
            drop(shared);
            if changed {
                ctx.request_repaint_of(egui::ViewportId::ROOT);
            }
            if started.elapsed() >= Duration::from_millis(25)
                && last_report.is_none_or(|last: Instant| last.elapsed() >= Duration::from_secs(1))
            {
                log::debug!("mpv control/state took {:?}", started.elapsed());
                last_report = Some(Instant::now());
            }
            wait = Duration::from_millis(if state.loaded && (state.playing || state.seeking) {
                25
            } else {
                100
            });
        }
    }

    fn collect_events(&mut self) {
        while let Some(event) = self.mpv.wait_event(0.0) {
            match event {
                Ok(Event::StartFile) => self.awaiting_restart = true,
                Ok(Event::FileLoaded) => self.opening = false,
                Ok(Event::PlaybackRestart | Event::EndFile(_)) => self.awaiting_restart = false,
                Err(error) => {
                    self.opening = false;
                    self.awaiting_restart = false;
                    log::debug!("mpv event failed: {error}");
                }
                _ => {}
            }
        }
    }

    fn handle(&mut self, command: Command, boundary: Option<f64>) {
        let mpv = self.mpv;
        match command {
            Command::Load(path) => {
                self.back_step = None;
                self.indexed_mkv.reset();
                self.recording = None;
                if mpv.get_property::<bool>("eof-reached").unwrap_or(false) {
                    mpv.set_property("pause", false).ok();
                }
                self.awaiting_restart = mpv
                    .command("loadfile", &[&path, "replace", "0", "start=0"])
                    .is_ok();
                self.opening = self.awaiting_restart;
                if self.awaiting_restart
                    && let Some(matroska) = recording_kind(&path)
                {
                    self.recording = Some(RecordingDuration::watch(path, matroska));
                }
            }
            Command::Close => {
                mpv.command("stop", &[]).ok();
                self.indexed_mkv.reset();
                self.awaiting_restart = false;
                self.opening = false;
                self.back_step = None;
                self.recording = None;
            }
            Command::Seek(seconds, kind) => self.seek(seconds, kind, boundary),
            Command::Pause(paused) => {
                mpv.set_property("pause", paused).ok();
            }
            Command::TogglePause => {
                if mpv.get_property::<bool>("eof-reached").unwrap_or(false) {
                    self.seek(0.0, SeekKind::Exact, boundary);
                    mpv.set_property("pause", false).ok();
                } else {
                    let paused = mpv.get_property::<bool>("pause").unwrap_or(false);
                    mpv.set_property("pause", !paused).ok();
                }
            }
            Command::Volume(volume) => {
                mpv.set_property("volume", ui_to_mpv_vol(volume)).ok();
            }
            Command::Mute(muted) => {
                mpv.set_property("mute", muted).ok();
            }
            Command::FrameStep => {
                if mpv.get_property::<bool>("pause").unwrap_or(true) {
                    mpv.command("frame-step", &[]).ok();
                }
            }
            Command::FrameBackStep => {
                self.back_step = None;
                if let Some(start) = boundary {
                    let Ok(position) = mpv.get_property::<f64>("time-pos") else {
                        return;
                    };
                    if position <= start {
                        return;
                    }
                    self.back_step = Some((position, start));
                }
                let was_playing = !mpv.get_property::<bool>("pause").unwrap_or(true);
                if mpv.command("frame-back-step", &[]).is_err() {
                    self.back_step = None;
                }
                if was_playing {
                    mpv.set_property("pause", false).ok();
                }
            }
        }
    }

    fn seek(&mut self, seconds: f64, kind: SeekKind, boundary: Option<f64>) {
        self.back_step = None;
        let mut target = seconds;
        let flags = match kind {
            SeekKind::Relative
                if boundary.is_some()
                    || self.indexed_mkv.active()
                    || (seconds > 0.0 && self.recording.is_some()) =>
            {
                let Ok(position) = self.mpv.get_property::<f64>("time-pos") else {
                    return;
                };
                target = position + seconds;
                "absolute+exact"
            }
            SeekKind::Relative => "relative+exact",
            SeekKind::Keyframes if boundary.is_none() => "absolute+keyframes+exact",
            _ => "absolute+exact",
        };
        if flags != "relative+exact" {
            target = target.max(boundary.unwrap_or(0.0));
            if let Some(path) = self
                .recording
                .as_ref()
                .and_then(RecordingDuration::matroska_path)
                && self.indexed_mkv.load_for_seek(self.mpv, path, target)
            {
                if self.indexed_mkv.take_source_changed() {
                    self.recording = Some(RecordingDuration::watch(path.to_owned(), true));
                }
                self.awaiting_restart = true;
                return;
            }
            if !self.indexed_mkv.active()
                && self
                    .recording
                    .as_ref()
                    .is_some_and(|r| r.reopen_for_seek(self.mpv, target))
            {
                self.awaiting_restart = true;
                return;
            }
        }
        if self
            .mpv
            .command("seek", &[&target.to_string(), flags])
            .is_ok()
        {
            self.awaiting_restart = true;
        }
    }

    fn read_state(&mut self) -> Playback {
        let mpv = self.mpv;
        let loaded = !self.opening && !mpv.get_property::<bool>("idle-active").unwrap_or(true);
        let mut position = mpv
            .get_property::<f64>("time-pos")
            .ok()
            .filter(|position| position.is_finite() && *position >= 0.0);
        let mut seeking =
            self.awaiting_restart || mpv.get_property::<bool>("seeking").unwrap_or(false);
        if let (Some((previous, start)), Some(time)) = (self.back_step, position)
            && time != previous
        {
            self.back_step = None;
            if time < start {
                self.seek(start, SeekKind::Exact, Some(start));
                position = Some(start);
                seeking = true;
            }
        }
        let mut duration = mpv.get_property::<f64>("duration").unwrap_or(0.0);
        if loaded && let Some(recording) = &mut self.recording {
            duration = duration.max(recording.latest());
        }
        let dimensions = (|| {
            let width = u32::try_from(mpv.get_property::<i64>("width").ok()?).ok()?;
            let height = u32::try_from(mpv.get_property::<i64>("height").ok()?).ok()?;
            (width > 0 && height > 0).then_some((width, height))
        })();
        Playback {
            revision: self.revision,
            position,
            dimensions,
            duration,
            loaded,
            playing: loaded && !mpv.get_property::<bool>("pause").unwrap_or(true),
            seekable: mpv.get_property::<bool>("seekable").unwrap_or(false),
            seeking,
            muted: mpv.get_property::<bool>("mute").unwrap_or(false),
            volume: mpv_to_ui_vol(mpv.get_property::<f64>("volume").unwrap_or(40.0)),
        }
    }
}

fn recording_kind(path: &str) -> Option<bool> {
    if path.contains("://") {
        return None;
    }
    let extension = std::path::Path::new(path).extension()?.to_str()?;
    if extension.eq_ignore_ascii_case("mkv") {
        Some(true)
    } else if extension.eq_ignore_ascii_case("ts") || extension.eq_ignore_ascii_case("m2ts") {
        Some(false)
    } else {
        None
    }
}

fn ui_to_mpv_vol(volume: u32) -> f64 {
    ((volume as f64 / 100.0).sqrt() * 100.0).min(100.0)
}

fn mpv_to_ui_vol(volume: f64) -> u32 {
    ((volume / 100.0).powi(2) * 100.0).round() as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::{Result, ensure};
    use std::io::Write;

    #[cfg(windows)]
    fn logical_reads() -> u64 {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetProcessIoCounters(process: *mut c_void, counters: *mut [u64; 6]) -> i32;
            fn GetCurrentProcess() -> *mut c_void;
        }
        let mut counters = [0; 6];
        unsafe {
            GetProcessIoCounters(GetCurrentProcess(), &mut counters);
        }
        counters[3]
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "opt-in HDD test using an existing user-authorized lab fixture"]
    fn benchmark_growing_mkv_matrix() -> Result<()> {
        if std::env::var_os("CHRONOS_GROWING_MKV").is_none() {
            eprintln!("Skipping the opt-in HDD test without CHRONOS_GROWING_MKV");
            return Ok(());
        }
        struct IndexLog;
        impl log::Log for IndexLog {
            fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
                metadata.target().ends_with("indexed_mkv")
            }
            fn log(&self, record: &log::Record<'_>) {
                if self.enabled(record.metadata()) {
                    println!("index {}", record.args());
                }
            }
            fn flush(&self) {}
        }
        static LOG: IndexLog = IndexLog;
        let _ = log::set_logger(&LOG);
        log::set_max_level(log::LevelFilter::Debug);
        let path = std::env::var("CHRONOS_GROWING_MKV")?;
        let targets = std::env::var("CHRONOS_STRESS_TARGETS")?
            .split(',')
            .map(str::parse::<f64>)
            .collect::<std::result::Result<Vec<_>, _>>()?;
        ensure!(!targets.is_empty() && targets.iter().all(|t| t.is_finite() && *t >= 0.0));
        let close_reopen = std::env::var("CHRONOS_STRESS_REOPEN").as_deref() == Ok("1");
        let probe_tail = std::env::var("CHRONOS_STRESS_TAIL").as_deref() == Ok("1");
        let (tx, rx) = mpsc::channel();
        let snapshot = Arc::new(Mutex::new(Playback::default()));
        let state = Arc::clone(&snapshot);
        let mpv = Arc::new(Mpv::with_initializer(|init| {
            init.set_property("vo", "null")?;
            init.set_property("ao", "null")?;
            init.set_property("pause", true)?;
            init.set_property("keep-open", true)
        })?);
        let worker_mpv = Arc::clone(&mpv);
        let worker = std::thread::spawn(move || {
            PlaybackWorker {
                mpv: &worker_mpv,
                recording: None,
                indexed_mkv: IndexedMkv::default(),
                awaiting_restart: false,
                opening: false,
                back_step: None,
                revision: 0,
            }
            .run(rx, state, egui::Context::default())
        });
        let mut revision = 0;
        let send = |command, revision: &mut u64| {
            *revision += 1;
            tx.send((command, *revision, None)).unwrap();
        };
        let open = |revision: &mut u64| -> Result<()> {
            let time = Instant::now();
            let reads = logical_reads();
            send(Command::Load(path.clone()), revision);
            wait_for(
                &snapshot,
                |s| {
                    s.revision == *revision
                        && s.loaded
                        && s.seekable
                        && s.position.is_some()
                        && !s.seeking
                },
                "open",
            )?;
            println!(
                "{}",
                serde_json::json!({
                    "operation": "open", "elapsed_ms": time.elapsed().as_secs_f64() * 1000.0,
                    "logical_read_bytes": logical_reads().saturating_sub(reads),
                    "visible_bytes": std::fs::metadata(&path)?.len(),
                })
            );
            Ok(())
        };
        open(&mut revision)?;
        let requests = targets
            .into_iter()
            .map(Some)
            .chain(probe_tail.then_some(None));
        for (sample, request) in requests.enumerate() {
            if sample > 0 && close_reopen {
                send(Command::Close, &mut revision);
                wait_for(&snapshot, |s| s.revision == revision && !s.loaded, "close")?;
                open(&mut revision)?;
            }
            let time = Instant::now();
            let reads = logical_reads();
            let visible_bytes = std::fs::metadata(&path)?.len();
            let near_end = request.is_none();
            let target =
                request.unwrap_or_else(|| (snapshot.lock().unwrap().duration - 0.1).max(0.0));
            send(Command::Seek(target, SeekKind::Exact), &mut revision);
            let outcome = wait_for(
                &snapshot,
                |s| {
                    s.revision == revision
                        && !s.playing
                        && !s.seeking
                        && s.position.is_some_and(|position| {
                            let error = position - target;
                            let early = if near_end { 4.0 } else { 0.034 };
                            (-early..=0.034).contains(&error)
                        })
                },
                "exact seek",
            );
            let result = *snapshot.lock().unwrap();
            let temporary_cues = mpv
                .get_property::<String>("path")?
                .starts_with("chronos-mkv://");
            let logical_read_bytes = logical_reads().saturating_sub(reads);
            let bounded = !near_end || (temporary_cues && logical_read_bytes <= 96 * 1024 * 1024);
            println!(
                "{}",
                serde_json::json!({
                    "operation": if near_end { "seek_tail" } else { "seek" },
                    "sample": sample, "target": target,
                    "landed": result.position, "duration": result.duration,
                    "pass": outcome.is_ok() && bounded,
                    "elapsed_ms": time.elapsed().as_secs_f64() * 1000.0,
                    "logical_read_bytes": logical_read_bytes,
                    "visible_bytes": visible_bytes,
                    "temporary_cues": temporary_cues,
                })
            );
            outcome?;
            ensure!(
                bounded,
                "near-tail seek fell back to unbounded payload reading"
            );
        }
        drop(tx);
        worker.join().unwrap();
        Ok(())
    }

    fn wait_for(
        snapshot: &Mutex<Playback>,
        condition: impl Fn(Playback) -> bool,
        label: &str,
    ) -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let state = *snapshot.lock().unwrap();
            if condition(state) {
                return Ok(());
            }
            ensure!(
                Instant::now() < deadline,
                "{label}: loaded={}, position={:?}, duration={}, seeking={}",
                state.loaded,
                state.position,
                state.duration,
                state.seeking
            );
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    #[test]
    #[ignore = "requires a sized-Cluster OBS MKV still being written"]
    fn worker_seeks_in_large_unfinalized_obs_recording() -> Result<()> {
        if std::env::var_os("CHRONOS_GROWING_MKV").is_none() {
            eprintln!("Skipping the opt-in HDD test without CHRONOS_GROWING_MKV");
            return Ok(());
        }
        let path = std::env::var("CHRONOS_GROWING_MKV")?;
        let target: f64 = std::env::var("CHRONOS_GROWING_TARGET")?.parse()?;
        let (tx, rx) = mpsc::channel();
        let snapshot = Arc::new(Mutex::new(Playback::default()));
        let state = Arc::clone(&snapshot);
        let mpv = Arc::new(Mpv::with_initializer(|init| {
            init.set_property("vo", "null")?;
            init.set_property("ao", "null")?;
            init.set_property("pause", true)?;
            init.set_property("keep-open", true)
        })?);
        let worker_mpv = Arc::clone(&mpv);
        let worker = std::thread::spawn(move || {
            PlaybackWorker {
                mpv: &worker_mpv,
                recording: None,
                indexed_mkv: IndexedMkv::default(),
                awaiting_restart: false,
                opening: false,
                back_step: None,
                revision: 0,
            }
            .run(rx, state, egui::Context::default());
        });
        tx.send((Command::Load(path), 1, None)).unwrap();
        wait_for(
            &snapshot,
            |s| s.loaded && s.seekable && !s.seeking && s.duration >= target,
            "open",
        )?;
        for (revision, seconds, boundary) in [
            (2, target, None),
            (3, 0.0, Some(3.0)),
            (4, target, Some(3.0)),
        ] {
            let start = Instant::now();
            tx.send((Command::Seek(seconds, SeekKind::Exact), revision, boundary))
                .unwrap();
            let expected = seconds.max(boundary.unwrap_or(0.0));
            wait_for(
                &snapshot,
                |s| {
                    s.revision == revision
                        && !s.playing
                        && !s.seeking
                        && s.position
                            .is_some_and(|position| (position - expected).abs() <= 0.04)
                },
                "exact seek",
            )?;
            println!("seek to {expected:.3} in {:?}", start.elapsed());
            ensure!(
                mpv.get_property::<String>("path")?
                    .starts_with("chronos-mkv://"),
                "temporary Cues were not used"
            );
        }
        if let Ok(next) = std::env::var("CHRONOS_GROWING_NEXT_TARGET") {
            let next: f64 = next.parse()?;
            wait_for(
                &snapshot,
                |s| !s.playing && s.duration >= next,
                "appended frames",
            )?;
            let started = Instant::now();
            tx.send((Command::Seek(next, SeekKind::Exact), 5, Some(3.0)))
                .unwrap();
            wait_for(
                &snapshot,
                |s| {
                    s.revision == 5
                        && !s.playing
                        && !s.seeking
                        && s.position
                            .is_some_and(|position| (position - next).abs() <= 0.04)
                },
                "seek into appended frames",
            )?;
            println!(
                "seek into appended frames at {next:.3} in {:?}",
                started.elapsed()
            );
            tx.send((Command::Pause(false), 6, None)).unwrap();
            wait_for(
                &snapshot,
                |s| {
                    s.revision == 6
                        && s.playing
                        && s.position.is_some_and(|position| position > next + 0.05)
                },
                "resume after append",
            )?;
        }
        drop(tx);
        worker.join().unwrap();
        Ok(())
    }

    #[test]
    #[ignore = "requires ffmpeg with libx264 on PATH"]
    fn worker_seeks_while_paused_in_finished_and_growing_media() -> Result<()> {
        ffmpeg_next::init()?;
        let dir = std::env::temp_dir().join(format!("chronos-paused-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;

        for ext in ["mp4", "mkv", "ts"] {
            let full = dir.join(format!("full.{ext}"));
            let mut ffmpeg = std::process::Command::new("ffmpeg");
            ffmpeg.args([
                "-nostdin",
                "-y",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=size=32x32:rate=10",
                "-t",
                "40",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-g",
                "10",
            ]);
            if ext == "mkv" {
                ffmpeg.args(["-live", "1"]);
            }
            ensure!(
                ffmpeg.arg(&full).status()?.success(),
                "Generating {ext} fixture"
            );
            let bytes = std::fs::read(full)?;
            let cut = if ext == "mp4" {
                bytes.len()
            } else {
                bytes.len() * 3 / 4
            };
            let media = dir.join(format!("play.{ext}"));
            let mut source = std::fs::File::create(&media)?;
            source.write_all(&bytes[..cut])?;
            source.flush()?;

            let (tx, rx) = mpsc::channel();
            let snapshot = Arc::new(Mutex::new(Playback::default()));
            let state = Arc::clone(&snapshot);
            let mpv = Mpv::with_initializer(|init| {
                init.set_property("vo", "null")?;
                init.set_property("ao", "null")?;
                init.set_property("pause", true)?;
                init.set_property("keep-open", true)
            })?;
            let worker = std::thread::spawn(move || {
                PlaybackWorker {
                    mpv: &mpv,
                    recording: None,
                    indexed_mkv: IndexedMkv::default(),
                    awaiting_restart: false,
                    opening: false,
                    back_step: None,
                    revision: 0,
                }
                .run(rx, state, egui::Context::default());
            });
            tx.send((Command::Load(media.to_string_lossy().into_owned()), 1, None))
                .unwrap();
            wait_for(
                &snapshot,
                |s| {
                    s.revision == 1
                        && s.loaded
                        && s.position.is_some()
                        && s.seekable
                        && !s.seeking
                        && !s.playing
                },
                ext,
            )?;

            tx.send((Command::Seek(0.0, SeekKind::Exact), 2, Some(3.0)))
                .unwrap();
            wait_for(
                &snapshot,
                |s| {
                    s.revision == 2
                        && !s.seeking
                        && !s.playing
                        && s.position.is_some_and(|t| (t - 3.0).abs() <= 0.11)
                },
                ext,
            )?;

            if cut < bytes.len() {
                source.write_all(&bytes[cut..])?;
                source.flush()?;
                wait_for(&snapshot, |s| s.duration >= 39.0, ext)?;
            }
            tx.send((Command::Seek(37.0, SeekKind::Exact), 3, Some(3.0)))
                .unwrap();
            wait_for(
                &snapshot,
                |s| {
                    s.revision == 3
                        && !s.seeking
                        && !s.playing
                        && s.position.is_some_and(|t| (t - 37.0).abs() <= 0.11)
                },
                ext,
            )?;
            tx.send((Command::Pause(false), 4, None)).unwrap();
            wait_for(&snapshot, |s| s.revision == 4 && s.playing, ext)?;
            tx.send((Command::Seek(9.0, SeekKind::Exact), 5, Some(3.0)))
                .unwrap();
            tx.send((Command::Pause(true), 6, None)).unwrap();
            wait_for(
                &snapshot,
                |s| {
                    s.revision == 6
                        && !s.playing
                        && !s.seeking
                        && s.position.is_some_and(|t| (9.0..9.5).contains(&t))
                },
                ext,
            )?;

            drop(tx);
            worker.join().unwrap();
        }
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }
}
