//! Follow the Matroska timeline without decoding packets or requiring final Cues.
use super::indexed_mkv::{has_finalized_index, open_probe_file, tail_offset};
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::Duration;

pub(super) struct RecordingDuration {
    _stop: mpsc::Sender<()>,
    path: Arc<str>,
    updates: Receiver<(u64, f64)>,
    size: u64,
    latest: f64,
}

impl RecordingDuration {
    pub(super) fn watch(path: Arc<str>) -> Self {
        let source = Arc::clone(&path);
        let (stop, stopped) = mpsc::channel();
        let (updates, receiver) = mpsc::channel();
        thread::spawn(move || {
            let Ok(file) = open_probe_file(&source) else {
                return;
            };
            let Ok(visible) = file.metadata().map(|metadata| metadata.len()) else {
                return;
            };
            let mut input = BufReader::new(file);
            if has_finalized_index(&mut input, visible) {
                return;
            }
            let mut timeline = Timeline::default();
            if let Some((offset, origin, scale)) = tail_offset(&mut input, visible) {
                timeline.offset = offset;
                timeline.first_cluster = Some(origin);
                timeline.scale = Some(scale);
            }
            let mut last_size = None;
            let mut observed_size = visible;
            loop {
                let Ok(size) = input.get_ref().metadata().map(|m| m.len()) else {
                    break;
                };
                if size < observed_size {
                    timeline = Timeline::default();
                    last_size = None;
                }
                observed_size = size;
                // Bound each batch so replacing a large recording cancels promptly.
                if last_size != Some(size) {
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
                        }
                        Err(error) => {
                            log::warn!("Cannot read Matroska timeline: {error}");
                            break;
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
            path,
            updates: receiver,
            size: 0,
            latest: 0.0,
        }
    }

    pub(super) fn path(&self) -> &Arc<str> {
        &self.path
    }

    pub(super) fn latest(&mut self) -> f64 {
        for (size, seconds) in self.updates.try_iter() {
            self.latest = if size < self.size {
                seconds
            } else {
                self.latest.max(seconds)
            };
            self.size = size;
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
                    // timestamps to track the playable end of the recording.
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
