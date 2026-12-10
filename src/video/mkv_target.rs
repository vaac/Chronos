//! Bounded random access to the sized Cluster chain written by ordinary OBS MKV.
use super::{CLUSTER, Index, MIN_BYTES, cluster_keyframe, element, invalid, number, vint};
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};

const WINDOW: u64 = 8 * 1024 * 1024;
const CHUNK: usize = 512 * 1024;
const MAX_PROBES: usize = 10;
const MAX_CHAIN: usize = 32;
const CLUSTER_ID: [u8; 4] = CLUSTER.to_be_bytes();

#[derive(Clone, Copy)]
struct Cluster {
    offset: u64,
    end: u64,
    tick: u64,
}

fn header(reader: &mut BufReader<File>, at: u64, visible: u64) -> io::Result<Cluster> {
    if visible.saturating_sub(at) < 6 {
        return Err(invalid());
    }
    let cluster = element(reader, at)?;
    if cluster.id != CLUSTER {
        return Err(invalid());
    }
    let end = cluster.end.ok_or_else(invalid)?;
    let limit = end.min(visible);
    let mut at = cluster.body;
    for _ in 0..4 {
        if at >= limit {
            break;
        }
        let field = element(reader, at)?;
        at = field.bounded_end(limit)?;
        match field.id {
            0xe7 => {
                return Ok(Cluster {
                    offset: cluster.offset,
                    end,
                    tick: field.read_number(reader, limit)?,
                });
            }
            0xbf | 0xec => (),
            _ => break,
        }
    }
    Err(invalid())
}

fn first_link(
    reader: &mut BufReader<File>,
    start: u64,
    visible: u64,
    scratch: &mut [u8],
    scan_bytes: &mut u64,
) -> Option<Cluster> {
    let end = visible.min(start.saturating_add(WINDOW));
    let mut at = start;
    while end.saturating_sub(at) >= CLUSTER_ID.len() as u64 {
        let length = (end - at).min(scratch.len() as u64) as usize;
        reader.seek(SeekFrom::Start(at)).ok()?;
        reader.read_exact(&mut scratch[..length]).ok()?;
        *scan_bytes += length as u64;
        for (delta, bytes) in scratch[..length].windows(CLUSTER_ID.len()).enumerate() {
            if bytes != CLUSTER_ID {
                continue;
            }
            let Ok(candidate) = header(reader, at + delta as u64, visible) else {
                continue;
            };
            // Accept an unanchored signature only when its declared size leads to
            // the next valid Cluster header with a later timestamp.
            if candidate.end < visible
                && header(reader, candidate.end, visible)
                    .is_ok_and(|next| next.tick > candidate.tick)
            {
                return Some(candidate);
            }
        }
        at += (length - CLUSTER_ID.len() + 1) as u64;
    }
    None
}

fn last_complete(
    reader: &mut BufReader<File>,
    first: u64,
    visible: u64,
    scratch: &mut [u8],
    scan_bytes: &mut u64,
) -> Option<Cluster> {
    let start = visible.saturating_sub(WINDOW).max(first);
    let mut tail = first_link(reader, start, visible, scratch, scan_bytes)?;
    for _ in 0..MAX_CHAIN {
        let Ok(next) = header(reader, tail.end, visible) else {
            return Some(tail);
        };
        if next.end > visible || next.tick <= tail.tick {
            return Some(tail);
        }
        tail = next;
    }
    None
}

pub(in crate::video) fn tail_offset(
    reader: &mut BufReader<File>,
    visible: u64,
) -> Option<(u64, u64, u64)> {
    if visible < MIN_BYTES {
        return None;
    }
    let index = Index::open(reader, visible).ok()??;
    let first = header(reader, index.first_cluster, visible).ok()?;
    let tail = last_complete(reader, first.offset, visible, &mut vec![0; CHUNK], &mut 0)?;
    Some((tail.offset, first.tick, index.scale))
}

pub(super) struct TargetIndex {
    pub(super) cues: Vec<(u64, u64)>,
    pub(super) lower: f64,
    pub(super) upper: f64,
    pub(super) scan_bytes: u64,
}

fn last_video_tick(reader: &mut BufReader<File>, cluster: Cluster, track: u64) -> Option<u64> {
    let entry = element(reader, cluster.offset).ok()?;
    let mut at = entry.body;
    let mut latest = cluster.tick;
    for _ in 0..8192 {
        if at >= cluster.end {
            return Some(latest);
        }
        let field = element(reader, at).ok()?;
        at = field.bounded_end(cluster.end).ok()?;
        if field.id == 0xa3 && vint(reader, false).ok().flatten()? == track {
            if reader.stream_position().ok()?.checked_add(3)? > at {
                return None;
            }
            let relative = number(reader, 2).ok()? as i16;
            latest = latest.max(cluster.tick.saturating_add_signed(i64::from(relative)));
        }
    }
    None
}

pub(super) fn find(
    index: &Index,
    reader: &mut BufReader<File>,
    visible: u64,
    target: f64,
) -> Option<TargetIndex> {
    if !target.is_finite() || index.scale == 0 {
        return None;
    }
    let mut scratch = vec![0; CHUNK];
    let first = header(reader, index.first_cluster, visible).ok()?;
    let mut scan_bytes = 0;
    let last = last_complete(reader, first.offset, visible, &mut scratch, &mut scan_bytes)?;
    let scale = index.scale as f64 / 1e9;
    let mut target_tick = first.tick.saturating_add((target / scale).floor() as u64);
    let lookbehind = (8.0 / scale) as u64;
    let lookahead = (4.0 / scale) as u64;
    if target_tick > last.tick {
        let playable_tick = last_video_tick(reader, last, index.video)?;
        if target_tick.saturating_sub(playable_tick) > lookahead {
            return None;
        }
        // The duration watcher can see blocks inside the unfinished next Cluster.
        // Keep near-tail seeks on the indexed view until that Cluster is complete.
        target_tick = target_tick.min(playable_tick);
    }
    let wanted = target_tick.saturating_sub(lookbehind);
    let mut lower = first;
    let mut upper = last;
    if wanted > last.tick || last.tick <= first.tick {
        return None;
    }
    for _ in 0..MAX_PROBES {
        if wanted.saturating_sub(lower.tick) <= lookbehind || lower.end >= upper.offset {
            break;
        }
        let ratio =
            ((wanted - lower.tick) as f64 / (upper.tick - lower.tick) as f64).clamp(0.1, 0.9);
        let guess = lower.offset + ((upper.offset - lower.offset) as f64 * ratio) as u64;
        let guess = guess.saturating_sub(WINDOW / 4).max(lower.end);
        let sample = first_link(reader, guess, visible, &mut scratch, &mut scan_bytes)?;
        if sample.offset >= upper.offset || sample.tick <= lower.tick || sample.tick >= upper.tick {
            break;
        }
        if sample.tick <= wanted {
            lower = sample;
        } else {
            upper = sample;
        }
    }

    let mut at = lower.offset;
    let mut cues = Vec::new();
    let mut last_tick = lower.tick;
    let mut last_checked = None;
    for _ in 0..MAX_CHAIN {
        let sample = header(reader, at, visible).ok()?;
        if sample.end > visible || sample.tick < last_tick {
            break;
        }
        let entry = element(reader, at).ok()?;
        let (_, key) = cluster_keyframe(reader, &entry, sample.end, index.video).ok()?;
        if let Some(key) = key {
            cues.push((key, at.checked_sub(index.segment_body)?));
        }
        last_tick = sample.tick;
        last_checked = Some(sample);
        if cues.len() >= 4 && last_tick >= target_tick.saturating_add(lookahead)
            || sample.end >= last.end
        {
            break;
        }
        at = sample.end;
    }
    let anchor = cues.iter().rev().find(|&&(tick, _)| tick <= target_tick)?.0;
    if cues.len() < 4 || target_tick.saturating_sub(anchor) > lookbehind {
        return None;
    }
    if target_tick > last_tick {
        last_tick = last_video_tick(reader, last_checked?, index.video)?;
        if target_tick > last_tick {
            return None;
        }
    }
    let lower = cues[0].0.saturating_sub(first.tick) as f64 * scale;
    let upper = last_tick.saturating_sub(first.tick) as f64 * scale;
    Some(TargetIndex {
        cues,
        lower,
        upper,
        scan_bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::OpenOptions;
    use std::io::Write;
    use std::sync::atomic::{AtomicU32, Ordering};

    #[test]
    fn requires_adjacent_cluster_with_increasing_time() -> io::Result<()> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!(
            "chronos-cluster-link-{}-{}.mkv",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)?;
        let mut bytes = vec![0x1f, 0x43, 0xb6, 0x75, 0x83, 0xe7, 0x81, 0x07, 0];
        bytes.extend([0x1f, 0x43, 0xb6, 0x75, 0x83, 0xe7, 0x81, 0x09]);
        bytes.extend([0x1f, 0x43, 0xb6, 0x75, 0x83, 0xe7, 0x81, 0x0a]);
        file.write_all(&bytes)?;
        let len = bytes.len() as u64;
        let mut reader = BufReader::new(file);
        let mut scratch = [0; 16];
        let mut window_read = 0;
        assert_eq!(
            first_link(&mut reader, 0, len, &mut scratch, &mut window_read)
                .unwrap()
                .offset,
            9
        );
        assert_eq!(
            first_link(&mut reader, 0, len - 1, &mut scratch, &mut window_read).map(|a| a.offset),
            None
        );
        assert_eq!(
            header(&mut reader, 0, 7).err().unwrap().kind(),
            io::ErrorKind::InvalidData
        );
        drop(reader);
        std::fs::remove_file(path)?;
        Ok(())
    }
}
