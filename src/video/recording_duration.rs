//! Track the written timeline of growing Matroska and MPEG-TS recordings.
use std::cell::Cell;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::Duration;

pub(super) struct RecordingDuration {
    _stop: mpsc::Sender<()>,
    updates: Receiver<(u64, f64)>,
    path: String,
    matroska: bool,
    opened_size: Cell<u64>,
    opened_end: Cell<f64>,
    scanned_size: u64,
    latest: f64,
}

impl RecordingDuration {
    pub(super) fn watch(path: String, matroska: bool) -> Self {
        let opened_size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let source = path.clone();
        let (stop, stopped) = mpsc::channel();
        let (updates, receiver) = mpsc::channel();
        thread::spawn(move || {
            let file = if matroska {
                super::indexed_mkv::open_probe_file(&source)
            } else {
                File::open(&source)
            };
            let Ok(file) = file else {
                return;
            };
            let mut input = BufReader::new(file);
            if matroska && super::indexed_mkv::has_finalized_index(&mut input, opened_size) {
                return;
            }
            let mut timeline = Timeline::default();
            if matroska
                && let Some((offset, origin, scale)) =
                    super::indexed_mkv::tail_offset(&mut input, opened_size)
            {
                timeline.offset = offset;
                timeline.first_cluster = Some(origin);
                timeline.scale = Some(scale);
            }
            let mut last_size = None;
            loop {
                let Ok(current_size) = input.get_ref().metadata().map(|m| m.len()) else {
                    break;
                };
                if last_size.is_some_and(|size| current_size < size) {
                    timeline = Timeline::default();
                }
                let size = if matroska && last_size.is_none() && opened_size > 0 {
                    current_size.min(opened_size)
                } else {
                    current_size
                };
                // Bound each batch so replacing a large recording cancels promptly.
                if last_size != Some(size) {
                    if !matroska {
                        // The MPEG-TS demuxer estimates duration from the written tail.
                        if let Ok(context) = ffmpeg_next::format::input(&source) {
                            let duration = context.duration();
                            if duration > 0 {
                                let seconds =
                                    duration as f64 / f64::from(ffmpeg_next::ffi::AV_TIME_BASE);
                                if updates.send((size, seconds)).is_err() {
                                    break;
                                }
                                last_size = Some(size);
                            }
                        }
                    } else {
                        match timeline.scan(&mut input, size) {
                            Ok(true) => {
                                if stopped.try_recv() == Err(mpsc::TryRecvError::Empty) {
                                    continue;
                                }
                                break;
                            }
                            Ok(false) => {
                                last_size = Some(size);
                                if updates.send((size, timeline.seconds())).is_err() {
                                    break;
                                }
                                if size < current_size {
                                    continue;
                                }
                            }
                            Err(error) => {
                                log::warn!("Cannot read Matroska timeline: {error}");
                                break;
                            }
                        }
                    }
                }
                if stopped.recv_timeout(Duration::from_secs(1)) != Err(RecvTimeoutError::Timeout) {
                    break;
                }
            }
        });
        Self {
            _stop: stop,
            updates: receiver,
            path,
            matroska,
            opened_size: Cell::new(opened_size),
            opened_end: Cell::new(0.0),
            scanned_size: 0,
            latest: 0.0,
        }
    }

    pub(super) fn matroska_path(&self) -> Option<&str> {
        self.matroska.then_some(&self.path)
    }

    // Some demuxers keep the file length from when it was opened. Refresh
    // their view only for seeks into newly appended data.
    pub(super) fn reopen_for_seek(&self, mpv: &libmpv2::Mpv, target: f64) -> bool {
        if self.scanned_size <= self.opened_size.get() {
            return false;
        }
        let duration = mpv.get_property::<f64>("duration").unwrap_or(0.0);
        if target <= self.opened_end.get().max(duration) {
            return false;
        }
        let start = format!("start={target}");
        if mpv
            .command("loadfile", &[&self.path, "replace", "0", &start])
            .is_err()
        {
            return false;
        }
        self.opened_size.set(self.scanned_size);
        self.opened_end.set(self.latest);
        true
    }

    pub(super) fn latest(&mut self) -> f64 {
        for (size, seconds) in self.updates.try_iter() {
            if size < self.scanned_size {
                self.latest = 0.0;
                self.opened_end.set(0.0);
                self.opened_size.set(size);
            }
            self.scanned_size = size;
            if size <= self.opened_size.get() {
                self.opened_end.set(self.opened_end.get().max(seconds));
            }
            self.latest = self.latest.max(seconds);
        }
        self.latest
    }
}

#[derive(Default)]
struct Timeline {
    offset: u64,
    scale: Option<u64>,
    first_cluster: Option<u64>,
    cluster: u64,
    latest: u64,
    skip_to: Option<u64>,
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid EBML element")
}

fn uint(r: &mut impl Read, bytes: usize) -> io::Result<u64> {
    let mut buf = [0; 8];
    if bytes > 8 {
        return Err(invalid());
    }
    r.read_exact(&mut buf[8 - bytes..])?;
    Ok(u64::from_be_bytes(buf))
}

fn vint(r: &mut impl Read, id: bool) -> io::Result<(u64, usize)> {
    let first = uint(r, 1)? as u8;
    let extra = first.leading_zeros() as usize;
    if extra >= 8 || (id && extra >= 4) {
        return Err(invalid());
    }
    let high = if id { first } else { first ^ (0x80 >> extra) };
    Ok((((high as u64) << (8 * extra)) | uint(r, extra)?, extra + 1))
}

impl Timeline {
    fn seconds(&self) -> f64 {
        self.latest.saturating_sub(self.first_cluster.unwrap_or(0)) as f64
            * self.scale.unwrap_or(1_000_000) as f64
            / 1e9
    }

    fn complete_cluster_at(
        r: &mut BufReader<impl Read + Seek>,
        offset: u64,
        size: u64,
    ) -> io::Result<bool> {
        let position = r.stream_position()?;
        r.seek(SeekFrom::Start(offset))?;
        let complete: io::Result<bool> = (|| {
            if vint(r, true)?.0 != 0x1f43b675 {
                return Ok(false);
            }
            let (length, width) = vint(r, false)?;
            Ok(length > 0
                && length != (1u64 << (7 * width)) - 1
                && length <= size.saturating_sub(r.stream_position()?))
        })();
        r.seek(SeekFrom::Start(position))?;
        match complete {
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::UnexpectedEof | io::ErrorKind::InvalidData
                ) =>
            {
                Ok(false)
            }
            result => result,
        }
    }

    // Descend only into these Matroska master elements. Skip packet payloads
    // by their declared lengths so payload bytes cannot resemble a Cluster ID.
    fn scan(&mut self, r: &mut BufReader<impl Read + Seek>, size: u64) -> io::Result<bool> {
        r.seek(SeekFrom::Start(self.offset))?;
        for _ in 0..4096 {
            if self.offset >= size {
                return Ok(false);
            }
            let header: io::Result<_> = (|| Ok((vint(r, true)?.0, vint(r, false)?)))();
            let (id, (len, width)) = match header {
                Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(false),
                result => result?,
            };
            let start = r.stream_position()?;
            let unknown = len == (1u64 << (7 * width)) - 1;

            if id == 0x1f43b675 {
                self.skip_to = None;
                if !unknown
                    && let Some(end) = start.checked_add(len).filter(|&end| end < size)
                    && Self::complete_cluster_at(r, end, size)?
                {
                    // Skip interior clusters while reading the tail's block
                    // timestamps for chapter-based seeks to the written end.
                    self.skip_to = Some(end);
                }
                self.offset = start;
                continue;
            }
            if matches!(id, 0x18538067 | 0x1549a966 | 0xa0) {
                self.offset = start;
                continue;
            }
            if unknown {
                return Err(invalid());
            }
            let end = start.checked_add(len).ok_or_else(invalid)?;
            // Retry a partially written element on the next size change.
            if end > size {
                return Ok(false);
            }
            match id {
                0x2ad7b1 => self.scale = Some(uint(r, len as usize)?),
                0xe7 => {
                    self.cluster = uint(r, len as usize)?;
                    self.first_cluster.get_or_insert(self.cluster);
                    if let Some(cluster_end) = self.skip_to.take() {
                        self.latest = self.latest.max(self.cluster);
                        let position = r.stream_position()?;
                        let jump = cluster_end.checked_sub(position).ok_or_else(invalid)?;
                        r.seek_relative(i64::try_from(jump).map_err(|_| invalid())?)?;
                        self.offset = cluster_end;
                        continue;
                    }
                }
                0xa3 | 0xa1 => {
                    let (_, track_width) = vint(r, false)?;
                    if len < track_width as u64 + 3 {
                        return Err(invalid());
                    }
                    let relative = uint(r, 2)? as i16;
                    self.latest = self
                        .latest
                        .max(self.cluster.saturating_add_signed(i64::from(relative)));
                }
                _ => {}
            }
            let position = r.stream_position()?;
            r.seek_relative(i64::try_from(end - position).map_err(|_| invalid())?)?;
            self.offset = end;
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn preserves_the_last_written_timestamp_in_sized_clusters() {
        let mut bytes = vec![
            0x1f, 0x43, 0xb6, 0x75, 0x8a, 0xe7, 0x82, 0x03, 0xe8, // first cluster, 1000
            0xa3, 0x84, 0x81, 0x01, 0xf4, 0x80, // block at 1500
            0x1f, 0x43, 0xb6, 0x75, 0x8a, 0xe7, 0x82, 0x07, 0xd0, // second cluster, 2000
        ];
        let mut timeline = Timeline::default();
        let mut input = BufReader::new(Cursor::new(&bytes[..]));
        assert!(!timeline.scan(&mut input, bytes.len() as u64).unwrap());
        assert_eq!(timeline.seconds(), 0.5);

        bytes.extend_from_slice(&[
            0xa3, 0x84, 0x81, 0x01, 0xf4, 0x80, // block at 2500
            0x1c, 0x53, 0xbb, 0x6b, 0x80, // Cues
        ]);
        let mut input = BufReader::new(Cursor::new(&bytes[..]));
        assert!(!timeline.scan(&mut input, bytes.len() as u64).unwrap());
        assert_eq!(timeline.seconds(), 1.5);

        let mut reopened = Timeline::default();
        assert!(!reopened.scan(&mut input, bytes.len() as u64).unwrap());
        assert_eq!(reopened.seconds(), 1.5);
    }

    #[test]
    fn resumes_inside_an_unfinished_block() {
        let mut bytes = vec![
            0x18, 0x53, 0x80, 0x67, 0xff, // Segment, unknown size
            0x15, 0x49, 0xa9, 0x66, 0x87, // Info
            0x2a, 0xd7, 0xb1, 0x83, 0x1e, 0x84, 0x80, // 2 ms per tick
            0x1f, 0x43, 0xb6, 0x75, 0xff, // Cluster, unknown size
            0xe7, 0x82, 0x03, 0xe8, // recording starts at tick 1000
            0xa3, 0x84, 0x81, 0x27, 0x10, 0x80, // block at +10000
            0x1f, 0x43, 0xb6, 0x75, 0xff, 0xe7, 0x82, 0x52,
            0x08, // next cluster at tick 21000
            0xa3, 0x87, 0x81, 0xff, 0xfb, 0x80, // block at -5; payload to come
        ];
        let mut timeline = Timeline::default();
        let mut input = BufReader::new(Cursor::new(&bytes[..]));
        assert!(!timeline.scan(&mut input, bytes.len() as u64).unwrap());
        assert_eq!(timeline.seconds(), 20.0);
        bytes.extend_from_slice(&[0xe7, 0x81, 0xff]); // payload resembles a timestamp
        let mut input = BufReader::new(Cursor::new(&bytes[..]));
        assert!(!timeline.scan(&mut input, bytes.len() as u64).unwrap());
        assert!((timeline.seconds() - 39.99).abs() < 1e-9);
    }
}

#[cfg(test)]
mod growing_media_tests {
    use super::*;
    use crate::chapters::{Chapter, Chapters, SeekRange};
    use anyhow::{Result, ensure};
    use std::{fs, io::Write, process::Command, time::Instant};

    fn wait_for(mut ready: impl FnMut() -> bool) -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !ready() {
            ensure!(
                Instant::now() < deadline,
                "Timed out waiting for playback or timeline"
            );
            thread::sleep(Duration::from_millis(30));
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires ffmpeg with libx264 on PATH"]
    fn seek_across_appends_in_three_hour_recordings() -> Result<()> {
        ffmpeg_next::init().unwrap();
        let dir = std::env::temp_dir().join(format!("chronos-media-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        for ext in ["mkv", "ts"] {
            let full = dir.join(format!("full.{ext}"));
            let mut ffmpeg = Command::new("ffmpeg");
            ffmpeg.args([
                "-nostdin",
                "-y",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=size=32x32:rate=2",
                "-t",
                "10860",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-g",
                "4",
            ]);
            if ext == "mkv" {
                ffmpeg.args(["-live", "1"]);
            }
            ensure!(
                ffmpeg.arg(&full).status()?.success(),
                "Cannot create {ext} fixture"
            );
            let bytes = fs::read(full)?;
            let media = dir.join(format!("Recording.{ext}"));
            let cut = bytes.len() * 9 / 10;
            let mut writer = File::create(&media)?;
            writer.write_all(&bytes[..cut])?;
            writer.flush()?;
            let path = media.to_str().unwrap();
            let mut timeline = RecordingDuration::watch(path.to_owned(), ext == "mkv");
            let mpv = libmpv2::Mpv::with_initializer(|m| {
                m.set_property("vo", "null")?;
                m.set_property("ao", "null")?;
                m.set_property("pause", "yes")?;
                m.set_property("keep-open", "yes")
            })?;
            mpv.command("loadfile", &[path])?;
            wait_for(|| mpv.get_property::<f64>("time-pos").is_ok() && timeline.latest() > 9001.0)?;
            mpv.command("seek", &["9000", "absolute+exact"])?;
            wait_for(|| {
                mpv.get_property::<f64>("time-pos")
                    .is_ok_and(|t| (t - 9000.0).abs() < 0.51)
            })?;
            let mut chapters = Chapters::open(&media)?;
            chapters.save(vec![Chapter {
                time_ms: 9000000,
                name: "Start".into(),
            }])?;
            let start = Chapters::open(&media)?.entries[0].seconds();
            let old = SeekRange {
                start,
                end: timeline.latest(),
            };
            writer.write_all(&bytes[cut..])?;
            writer.flush()?;
            wait_for(|| timeline.latest() >= 10859.0)?;
            let grown = SeekRange {
                start,
                end: timeline.latest(),
            };
            assert!(grown.fraction(9300.0) < old.fraction(9300.0));
            let end = grown.end - 0.1;
            if !timeline.reopen_for_seek(&mpv, end) {
                mpv.command("seek", &[&end.to_string(), "absolute+exact"])?;
            }
            wait_for(|| {
                mpv.get_property::<f64>("time-pos")
                    .is_ok_and(|t| (t - end).abs() < 0.6)
            })?;
            assert!(mpv.get_property::<bool>("pause")?);
            assert_eq!(chapters.entries, Chapters::open(&media)?.entries);
        }
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
