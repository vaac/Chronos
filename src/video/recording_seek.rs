//! Prepare growing-MKV seeks without blocking the player or its render context.
use super::indexed_mkv::IndexedMkv;
use libmpv2::Mpv;
use std::sync::{Arc, Mutex, mpsc};

pub(super) enum Seek {
    Relative(f64),
    Exact(f64),
    Keyframes(f64),
}

pub(super) struct RecordingSeek {
    state: Arc<Mutex<State>>,
    wake: mpsc::SyncSender<()>,
}

#[derive(Default)]
struct State {
    generation: u64,
    serial: u64,
    target: Option<f64>,
    job: Option<Job>,
    source_changed: bool,
}

struct Job {
    path: Arc<str>,
    serial: u64,
    target: f64,
    flags: &'static str,
}

impl State {
    fn submit(&mut self, path: Arc<str>, seek: Seek, current: f64) {
        let (target, flags) = match seek {
            Seek::Relative(seconds) => (self.target.unwrap_or(current) + seconds, "absolute+exact"),
            Seek::Exact(target) => (target, "absolute+exact"),
            Seek::Keyframes(target) => (target, "absolute+keyframes+exact"),
        };
        if !target.is_finite() {
            return;
        }
        let target = target.max(0.0);
        self.serial = self.serial.wrapping_add(1);
        self.target = Some(target);
        self.job = Some(Job {
            path,
            serial: self.serial,
            target,
            flags,
        });
    }

    fn reset(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.serial = self.serial.wrapping_add(1);
        self.target = None;
        self.job = None;
        self.source_changed = false;
    }
}

impl RecordingSeek {
    pub(super) fn new(mpv: Arc<Mpv>) -> Self {
        let state = Arc::new(Mutex::new(State::default()));
        // One wakeup suffices because the mailbox holds only the latest request.
        let (wake, incoming) = mpsc::sync_channel(1);
        let shared = Arc::clone(&state);
        std::thread::spawn(move || {
            let mut indexed = IndexedMkv::default();
            let mut last_generation = 0;
            while incoming.recv().is_ok() {
                let (generation, job) = {
                    let mut state = shared.lock().unwrap();
                    (state.generation, state.job.take())
                };
                if generation != last_generation {
                    indexed.reset();
                    last_generation = generation;
                }
                let Some(job) = job else { continue };
                let mut dispatch = |command: &str, args: &[&str]| {
                    // Opening or closing a file invalidates work even if it is
                    // already being prepared. The lock covers only dispatch.
                    let state = shared.lock().unwrap();
                    state.serial == job.serial && mpv.command(command, args).is_ok()
                };
                if !indexed.load_for_seek(&mpv, &job.path, job.target, &mut dispatch) {
                    dispatch("seek", &[&job.target.to_string(), job.flags]);
                }
                let changed = indexed.take_source_changed();
                let mut state = shared.lock().unwrap();
                if state.generation == generation {
                    state.source_changed |= changed;
                }
                if state.serial == job.serial {
                    state.target = None;
                }
            }
        });
        Self { state, wake }
    }

    pub(super) fn submit(&self, path: Arc<str>, seek: Seek, current: f64) {
        self.state.lock().unwrap().submit(path, seek, current);
        let _ = self.wake.try_send(());
    }

    pub(super) fn reset(&self) {
        self.state.lock().unwrap().reset();
        let _ = self.wake.try_send(());
    }

    pub(super) fn take_source_changed(&self) -> bool {
        std::mem::take(&mut self.state.lock().unwrap().source_changed)
    }
}

impl Drop for RecordingSeek {
    fn drop(&mut self) {
        self.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newer_seek_supersedes_pending_work_and_relative_steps_accumulate() {
        let mut state = State::default();
        let path: Arc<str> = "recording.mkv".into();
        state.submit(path.clone(), Seek::Keyframes(40.0), 10.0);
        let first = state.job.take().unwrap();
        state.submit(path.clone(), Seek::Relative(5.0), 10.0);
        state.submit(path, Seek::Relative(-2.0), 10.0);
        let latest = state.job.take().unwrap();
        assert_ne!(first.serial, state.serial);
        assert_eq!(latest.serial, state.serial);
        assert_eq!(latest.target, 43.0);
        assert_eq!(latest.flags, "absolute+exact");
        state.reset();
        assert_ne!(latest.serial, state.serial);
        assert!(state.job.is_none());
        assert!(state.target.is_none());
    }

    #[test]
    #[ignore = "requires an actively growing, sized-Cluster OBS MKV"]
    fn seeks_in_a_growing_recording_and_after_reopen() -> anyhow::Result<()> {
        use crate::video::recording_duration::RecordingDuration;
        use anyhow::ensure;
        use std::time::{Duration, Instant};

        fn wait(mut ready: impl FnMut() -> bool, operation: &str) -> anyhow::Result<()> {
            let deadline = Instant::now() + Duration::from_secs(5);
            while !ready() {
                ensure!(Instant::now() < deadline, "timed out: {operation}");
                std::thread::sleep(Duration::from_millis(10));
            }
            Ok(())
        }

        let path: Arc<str> = std::env::var("CHRONOS_MKV_TEST")?.into();
        let far: f64 = std::env::var("CHRONOS_MKV_TARGET")?.parse()?;
        let mpv = Arc::new(Mpv::with_initializer(|init| {
            init.set_property("vo", "null")?;
            init.set_property("ao", "null")?;
            init.set_property("pause", true)?;
            init.set_property("keep-open", true)
        })?);
        let worker = RecordingSeek::new(mpv.clone());
        let opened = || -> anyhow::Result<()> {
            mpv.command("loadfile", &[&path, "replace", "0", "start=0"])?;
            wait(
                || {
                    mpv.get_property::<f64>("time-pos").is_ok()
                        && !mpv.get_property::<bool>("seeking").unwrap_or(true)
                },
                "open",
            )
        };
        let seek = |request, target: f64, allowance: f64| -> anyhow::Result<()> {
            let before = Instant::now();
            worker.submit(path.clone(), request, mpv.get_property("time-pos")?);
            wait(
                || {
                    worker.state.lock().unwrap().target.is_none()
                        && !mpv.get_property::<bool>("seeking").unwrap_or(true)
                        && mpv.get_property::<f64>("time-pos").is_ok_and(|position| {
                            (-allowance..=0.034).contains(&(position - target))
                        })
                },
                &format!("seek to {target}"),
            )?;
            let position: f64 = mpv.get_property("time-pos")?;
            println!(
                "target={target:.3} landed={position:.3} elapsed={:?}",
                before.elapsed()
            );
            ensure!(
                mpv.get_property::<String>("path")?
                    .starts_with("chronos-mkv://")
            );
            ensure!(mpv.get_property::<bool>("pause")?);
            Ok(())
        };
        let mut recording = RecordingDuration::watch(path.clone());
        opened()?;
        wait(|| recording.latest() > far, "read initial written duration")?;
        seek(Seek::Exact(far), far, 0.034)?;
        seek(Seek::Relative(-5.0), far - 5.0, 0.034)?;
        seek(Seek::Exact(far / 2.0), far / 2.0, 0.034)?;
        let previous = recording.latest();
        wait(
            || recording.latest() > previous + 1.0,
            "read appended duration",
        )?;
        let end = recording.latest() - 0.1;
        seek(Seek::Exact(end), end, 4.0)?;
        worker.reset();
        mpv.command("stop", &[])?;
        wait(
            || mpv.get_property::<bool>("idle-active").unwrap_or(false),
            "close",
        )?;
        let start = Instant::now();
        opened()?;
        seek(Seek::Exact(far), far, 0.034)?;
        println!("reopen and exact seek elapsed={:?}", start.elapsed());
        if std::env::var_os("CHRONOS_MKV_WAIT_FOR_FINALIZE").is_some() {
            use crate::video::indexed_mkv::{has_finalized_index, open_probe_file};
            use std::io::{BufReader, Seek as _, SeekFrom};

            println!("ready for normal recording stop");
            let mut reader = BufReader::new(open_probe_file(&path)?);
            let deadline = Instant::now() + Duration::from_secs(45);
            loop {
                // OBS rewrites the header in place at normal stop.
                reader.seek(SeekFrom::Start(0))?;
                let size = reader.get_ref().metadata()?.len();
                if has_finalized_index(&mut reader, size) {
                    break;
                }
                ensure!(
                    Instant::now() < deadline,
                    "timed out waiting for final Cues"
                );
                std::thread::sleep(Duration::from_millis(100));
            }
            let target = far - 1.0;
            let start = Instant::now();
            worker.submit(path.clone(), Seek::Exact(target), far);
            wait(
                || {
                    mpv.get_property::<String>("path").ok().as_deref() == Some(path.as_ref())
                        && !mpv.get_property::<bool>("seeking").unwrap_or(true)
                        && mpv
                            .get_property::<f64>("time-pos")
                            .is_ok_and(|position| (position - target).abs() <= 0.034)
                },
                "switch to the finalized recording and seek",
            )?;
            ensure!(mpv.get_property::<bool>("pause")?);
            println!("finalized native seek elapsed={:?}", start.elapsed());
        }
        Ok(())
    }
}
