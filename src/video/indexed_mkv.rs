//! Supply temporary Cues for unfinished, sized-Cluster Matroska recordings.
use libmpv2::Mpv;
use libmpv2_sys::{mpv_stream_cb_add_ro, mpv_stream_cb_info};
use std::collections::{HashMap, VecDeque};
use std::ffi::{CStr, c_char, c_int, c_void};
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

#[path = "mkv_target.rs"]
mod mkv_target;
pub(super) use mkv_target::tail_offset;
pub(super) const MIN_BYTES: u64 = 128 * 1024 * 1024;
const MAX_HEADER: u64 = 1024 * 1024;
const MAX_CUES: usize = 100_000;
const SEGMENT: u32 = 0x18538067;
const CLUSTER: u32 = 0x1f43b675;
const TRACKS: u32 = 0x1654ae6b;
const INFO: u32 = 0x1549a966;
const CUES: u32 = 0x1c53bb6b;
const SEEK_HEAD: u32 = 0x114d9b74;

pub(super) fn open_probe_file(path: &str) -> io::Result<File> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_RANDOM_ACCESS: u32 = 0x1000_0000;
        // EBML metadata traversal skips most of the media. Avoid pulling payload
        // into the disk cache on behalf of the parser.
        std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_RANDOM_ACCESS)
            .open(path)
    }
    #[cfg(not(windows))]
    File::open(path)
}

pub(super) fn has_finalized_index(reader: &mut BufReader<File>, size: u64) -> bool {
    fn check(reader: &mut BufReader<File>, size: u64) -> io::Result<bool> {
        let limit = size.min(MAX_HEADER);
        let header = element(reader, 0)?;
        if header.id != 0x1a45dfa3 {
            return Ok(false);
        }
        let segment = element(reader, header.bounded_end(limit)?)?;
        if segment.id != SEGMENT || segment.end != Some(size) {
            return Ok(false);
        }
        let mut position = segment.body;
        let mut has_duration = false;
        let mut cue_position = None;
        while position < limit && (!has_duration || cue_position.is_none()) {
            let entry = element(reader, position)?;
            if entry.id == CLUSTER {
                break;
            }
            position = entry.bounded_end(limit)?;
            let mut child = entry.body;
            while child < position && matches!(entry.id, SEEK_HEAD | INFO) {
                let field = element(reader, child)?;
                child = field.bounded_end(position)?;
                if entry.id == INFO && field.id == 0x4489 {
                    let value = match child - field.body {
                        4 => f64::from(f32::from_bits(field.read_number(reader, child)? as u32)),
                        8 => f64::from_bits(field.read_number(reader, child)?),
                        _ => 0.0,
                    };
                    has_duration |= value.is_finite() && value > 0.0;
                }
                if entry.id == SEEK_HEAD && field.id == 0x4dbb {
                    let mut offset = field.body;
                    let mut id = None;
                    let mut relative = None;
                    while offset < child {
                        let seek = element(reader, offset)?;
                        offset = seek.bounded_end(child)?;
                        match seek.id {
                            0x53ab => id = Some(seek.read_number(reader, offset)?),
                            0x53ac => relative = Some(seek.read_number(reader, offset)?),
                            _ => (),
                        }
                    }
                    if id == Some(u64::from(CUES)) {
                        cue_position = relative.and_then(|offset| segment.body.checked_add(offset));
                    }
                }
            }
        }
        let Some(cue_position) =
            cue_position.filter(|&offset| offset >= segment.body && offset < size)
        else {
            return Ok(false);
        };
        if !has_duration {
            return Ok(false);
        }
        let cues = element(reader, cue_position)?;
        Ok(cues.id == CUES && cues.bounded_end(size)? > cues.body)
    }
    check(reader, size).unwrap_or(false)
}

struct Element {
    id: u32,
    offset: u64,
    body: u64,
    end: Option<u64>,
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "unsupported growing Matroska layout",
    )
}

fn number(reader: &mut impl Read, width: usize) -> io::Result<u64> {
    let mut bytes = [0; 8];
    let start = 8usize.checked_sub(width).ok_or_else(invalid)?;
    reader.read_exact(&mut bytes[start..])?;
    Ok(u64::from_be_bytes(bytes))
}

fn vint(reader: &mut impl Read, id: bool) -> io::Result<Option<u64>> {
    let first = number(reader, 1)? as u8;
    let extra = first.leading_zeros() as usize;
    if extra >= if id { 4 } else { 8 } {
        return Err(invalid());
    }
    let initial = if id { first } else { first ^ (0x80 >> extra) };
    let value = (u64::from(initial) << (8 * extra)) | number(reader, extra)?;
    Ok((id || value != (1u64 << (7 * (extra + 1))) - 1).then_some(value))
}

fn element(reader: &mut BufReader<File>, offset: u64) -> io::Result<Element> {
    let current = reader.stream_position()?;
    if let Ok(delta) = i64::try_from(i128::from(offset) - i128::from(current)) {
        reader.seek_relative(delta)?;
    } else {
        reader.seek(SeekFrom::Start(offset))?;
    }
    let id = vint(reader, true)?.ok_or_else(invalid)? as u32;
    let size = vint(reader, false)?;
    let body = reader.stream_position()?;
    let end = size
        .map(|len| body.checked_add(len).ok_or_else(invalid))
        .transpose()?;
    Ok(Element {
        id,
        offset,
        body,
        end,
    })
}

impl Element {
    fn bounded_end(&self, limit: u64) -> io::Result<u64> {
        self.end.filter(|end| *end <= limit).ok_or_else(invalid)
    }

    fn read_number(&self, reader: &mut BufReader<File>, limit: u64) -> io::Result<u64> {
        let width = self.bounded_end(limit)? - self.body;
        number(reader, usize::try_from(width).map_err(|_| invalid())?)
    }
}

fn video_track(reader: &mut BufReader<File>, tracks: &Element, limit: u64) -> io::Result<u64> {
    let end = tracks.bounded_end(limit)?;
    let mut position = tracks.body;
    let mut video = None;
    while position < end {
        let track = element(reader, position)?;
        position = track.bounded_end(end)?;
        if track.id != 0xae {
            continue;
        }
        let (mut number, mut kind) = (None, None);
        let mut field = track.body;
        while field < position {
            let entry = element(reader, field)?;
            field = entry.bounded_end(position)?;
            match entry.id {
                0xd7 => number = Some(entry.read_number(reader, position)?),
                0x83 => kind = Some(entry.read_number(reader, position)?),
                _ => (),
            }
        }
        if kind == Some(1) {
            let number = number.filter(|number| *number > 0).ok_or_else(invalid)?;
            if video.replace(number).is_some() {
                return Err(invalid());
            }
        }
    }
    video.ok_or_else(invalid)
}

fn cluster_keyframe(
    reader: &mut BufReader<File>,
    cluster: &Element,
    end: u64,
    video: u64,
) -> io::Result<(u64, Option<u64>)> {
    let mut position = cluster.body;
    let mut timestamp = None;
    while position < end {
        let child = element(reader, position)?;
        position = child.bounded_end(end)?;
        match child.id {
            0xe7 => timestamp = Some(child.read_number(reader, end)?),
            0xa3 => {
                let track = vint(reader, false)?.ok_or_else(invalid)?;
                if track == video {
                    if reader.stream_position()?.saturating_add(3) > position {
                        return Err(invalid());
                    }
                    let relative = number(reader, 2)? as i16;
                    let flags = number(reader, 1)?;
                    let time = timestamp.ok_or_else(invalid)?;
                    return Ok((
                        time,
                        (flags & 0x80 != 0)
                            .then(|| time.saturating_add_signed(i64::from(relative))),
                    ));
                }
            }
            // BlockGroup needs separate reference parsing. Skip these Clusters.
            0xa0 => break,
            _ => (),
        }
    }
    Ok((timestamp.ok_or_else(invalid)?, None))
}

struct Index {
    header: Vec<u8>,
    first_cluster: u64,
    segment_body: u64,
    scale: u64,
    video: u64,
    origin: Option<u64>,
    latest: u64,
    offset: u64,
    cues: Vec<(u64, u64)>,
}

impl Index {
    fn open(reader: &mut BufReader<File>, size: u64) -> io::Result<Option<Self>> {
        let limit = size.min(MAX_HEADER);
        let ebml = element(reader, 0)?;
        if ebml.id != 0x1a45dfa3 {
            return Ok(None);
        }
        let segment = element(reader, ebml.bounded_end(limit)?)?;
        if segment.id != SEGMENT || segment.end.is_some() {
            return Ok(None);
        }
        let mut at = segment.body;
        let mut video = None;
        let mut scale = 1_000_000;
        while at < limit {
            let entry = element(reader, at)?;
            match entry.id {
                CLUSTER => {
                    let mut header = vec![0; at as usize];
                    reader.seek(SeekFrom::Start(0))?;
                    reader.read_exact(&mut header)?;
                    return Ok(Some(Self {
                        header,
                        first_cluster: at,
                        segment_body: segment.body,
                        scale,
                        video: video.ok_or_else(invalid)?,
                        origin: None,
                        latest: 0,
                        offset: at,
                        cues: Vec::new(),
                    }));
                }
                SEEK_HEAD | CUES => return Ok(None),
                TRACKS => video = Some(video_track(reader, &entry, limit)?),
                INFO => {
                    let end = entry.bounded_end(limit)?;
                    let mut field = entry.body;
                    while field < end {
                        let info = element(reader, field)?;
                        field = info.bounded_end(end)?;
                        if info.id == 0x2ad7b1 {
                            scale = info.read_number(reader, end)?;
                            if scale == 0 {
                                return Err(invalid());
                            }
                        }
                    }
                }
                _ => (),
            }
            at = entry.bounded_end(limit)?;
        }
        Ok(None)
    }

    fn scan(&mut self, reader: &mut BufReader<File>, size: u64) -> io::Result<()> {
        let started = std::time::Instant::now();
        let mut count = 0;
        while self.offset < size {
            if count % 64 == 0 && started.elapsed() >= std::time::Duration::from_millis(750) {
                break;
            }
            count += 1;
            let entry = match element(reader, self.offset) {
                Ok(entry) => entry,
                Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => break,
                Err(error) => return Err(error),
            };
            let Some(end) = entry.end else {
                return Err(invalid());
            };
            if end > size {
                break;
            }
            if entry.id == CLUSTER {
                let (timestamp, keyframe) = cluster_keyframe(reader, &entry, end, self.video)?;
                self.origin.get_or_insert(timestamp);
                self.latest = timestamp;
                if let Some(keyframe) = keyframe {
                    if self.cues.len() >= MAX_CUES {
                        return Err(invalid());
                    }
                    self.cues.push((keyframe, entry.offset - self.segment_body));
                }
            } else if matches!(entry.id, CUES | SEGMENT | SEEK_HEAD) {
                return Err(invalid());
            }
            self.offset = end;
        }
        Ok(())
    }

    fn seconds(&self) -> f64 {
        self.latest.saturating_sub(self.origin.unwrap_or(0)) as f64 * self.scale as f64 / 1e9
    }

    fn prefix(&self, cues: &[(u64, u64)]) -> Arc<[u8]> {
        // Each fixed-width CuePoint occupies 34 bytes. Its offset includes the inserted Cues.
        const POINT_BYTES: usize = 34;
        let points = cues.len() * POINT_BYTES;
        let adjustment = (4 + size_width(points as u64) + points) as u64;
        let mut prefix = self.header.clone();
        let encoded = self.cue_points(cues, adjustment);
        debug_assert_eq!(encoded.len(), points);
        prefix.extend(ebml(CUES, &encoded));
        prefix.into()
    }

    fn cue_points(&self, cues: &[(u64, u64)], adjustment: u64) -> Vec<u8> {
        let mut output = Vec::with_capacity(cues.len() * 34);
        for &(time, position) in cues {
            let mut location = ebml(0xf7, &self.video.to_be_bytes());
            location.extend(ebml(0xf1, &(position + adjustment).to_be_bytes()));
            let mut point = ebml(0xb3, &time.to_be_bytes());
            point.extend(ebml(0xb7, &location));
            output.extend(ebml(0xbb, &point));
        }
        output
    }
}

fn ebml(id: u32, bytes: &[u8]) -> Vec<u8> {
    let id_width = 4 - (id.leading_zeros() / 8) as usize;
    let id = id.to_be_bytes();
    let len = bytes.len() as u64;
    let width = size_width(len);
    let size = (len | (1 << (7 * width))).to_be_bytes();
    let mut element = id[4 - id_width..].to_vec();
    element.extend_from_slice(&size[8 - width..]);
    element.extend_from_slice(bytes);
    element
}

fn size_width(len: u64) -> usize {
    (1..=8).find(|width| len < (1 << (7 * width)) - 1).unwrap()
}

struct View {
    file: File,
    prefix: Arc<[u8]>,
    first_cluster: u64,
    position: u64,
    source_position: Option<u64>,
}

static NEXT_VIEW: AtomicU64 = AtomicU64::new(1);
// A load command hands a single view to the libmpv open callback. Cancellation
// removes pending entries, and libmpv owns the opened view until close.
static PENDING: LazyLock<Mutex<HashMap<u64, View>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

unsafe extern "C" fn open(
    _: *mut c_void,
    uri: *mut c_char,
    info: *mut mpv_stream_cb_info,
) -> c_int {
    let Ok(uri) = unsafe { CStr::from_ptr(uri) }.to_str() else {
        return -1;
    };
    let Some(id) = uri
        .strip_prefix("chronos-mkv://")
        .and_then(|id| id.parse().ok())
    else {
        return -1;
    };
    let Some(view) = PENDING
        .lock()
        .ok()
        .and_then(|mut pending| pending.remove(&id))
    else {
        return -1;
    };
    unsafe {
        (*info).cookie = Box::into_raw(Box::new(view)).cast();
        (*info).read_fn = Some(read);
        (*info).seek_fn = Some(seek);
        (*info).size_fn = Some(size);
        (*info).close_fn = Some(close);
    }
    0
}

unsafe extern "C" fn read(cookie: *mut c_void, buffer: *mut c_char, len: u64) -> i64 {
    let view = unsafe { &mut *cookie.cast::<View>() };
    let Ok(len) = usize::try_from(len.min(isize::MAX as u64)) else {
        return -1;
    };
    if len == 0 {
        return 0;
    }
    let buffer = unsafe { std::slice::from_raw_parts_mut(buffer.cast::<u8>(), len) };
    let prefix_len = view.prefix.len() as u64;
    let count = if view.position < prefix_len {
        let prefix = &view.prefix[view.position as usize..];
        let count = buffer.len().min(prefix.len());
        buffer[..count].copy_from_slice(&prefix[..count]);
        count
    } else {
        let offset = view.position - prefix_len + view.first_cluster;
        if view.source_position != Some(offset) && view.file.seek(SeekFrom::Start(offset)).is_err()
        {
            return -1;
        }
        let Ok(count) = view.file.read(buffer) else {
            return -1;
        };
        view.source_position = offset.checked_add(count as u64);
        count
    };
    view.position += count as u64;
    count as i64
}

unsafe extern "C" fn seek(cookie: *mut c_void, offset: i64) -> i64 {
    if offset >= 0 {
        unsafe { (*cookie.cast::<View>()).position = offset as u64 };
    }
    offset
}

unsafe extern "C" fn size(cookie: *mut c_void) -> i64 {
    let view = unsafe { &*cookie.cast::<View>() };
    view.file
        .metadata()
        .ok()
        .and_then(|meta| {
            meta.len()
                .checked_add(view.prefix.len() as u64 - view.first_cluster)
        })
        .and_then(|size| i64::try_from(size).ok())
        .unwrap_or(-1)
}

unsafe extern "C" fn close(cookie: *mut c_void) {
    drop(unsafe { Box::from_raw(cookie.cast::<View>()) });
}

#[derive(Default)]
pub(super) struct IndexedMkv {
    registered: bool,
    pending: Option<u64>,
    index: Option<Index>,
    indexed_until: Option<f64>,
    indexed_from: f64,
    attempted_size: u64,
    identity: Option<(u64, [u8; 16])>,
    windows: VecDeque<mkv_target::TargetIndex>,
    source_changed: bool,
}

#[cfg(windows)]
fn file_identity(file: &File) -> Option<(u64, [u8; 16])> {
    use std::os::windows::io::AsRawHandle;
    #[repr(C)]
    struct FileIdInfo {
        volume: u64,
        id: [u8; 16],
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFileInformationByHandleEx(
            handle: *mut c_void,
            class: i32,
            info: *mut c_void,
            size: u32,
        ) -> i32;
    }
    let mut info = FileIdInfo {
        volume: 0,
        id: [0; 16],
    };
    // FileIdInfo identifies a directory entry's target, even when its path is reused.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            18,
            (&mut info as *mut FileIdInfo).cast(),
            size_of::<FileIdInfo>() as u32,
        )
    };
    (ok != 0).then_some((info.volume, info.id))
}

#[cfg(not(windows))]
fn file_identity(_: &File) -> Option<(u64, [u8; 16])> {
    None
}

impl IndexedMkv {
    pub(super) fn reset(&mut self) {
        if let Some(id) = self.pending.take() {
            if let Ok(mut pending) = PENDING.lock() {
                pending.remove(&id);
            }
        }
        self.index = None;
        self.indexed_until = None;
        self.indexed_from = 0.0;
        self.attempted_size = 0;
        self.identity = None;
        self.windows.clear();
        self.source_changed = false;
    }

    pub(super) fn active(&self) -> bool {
        self.indexed_until.is_some()
    }

    pub(super) fn take_source_changed(&mut self) -> bool {
        std::mem::take(&mut self.source_changed)
    }

    fn covers(&self, target: f64) -> bool {
        self.indexed_until
            .is_some_and(|until| (self.indexed_from..=until).contains(&target))
            || self.active()
                && self
                    .windows
                    .iter()
                    .any(|window| (window.lower..=window.upper).contains(&target))
    }

    fn reopen_original(
        &mut self,
        path: &str,
        target: f64,
        dispatch: &mut impl FnMut(&str, &[&str]) -> bool,
    ) -> bool {
        if !dispatch(
            "loadfile",
            &[path, "replace", "0", &format!("start={target}")],
        ) {
            return false;
        }
        self.reset();
        true
    }

    pub(super) fn load_for_seek(
        &mut self,
        mpv: &Mpv,
        path: &str,
        target: f64,
        dispatch: &mut impl FnMut(&str, &[&str]) -> bool,
    ) -> bool {
        if !self.active() && target <= 20.0 {
            return false;
        }
        match self.load(mpv, path, target, dispatch) {
            Ok(true) => true,
            Ok(false) => {
                self.active()
                    && !self.covers(target)
                    && self.reopen_original(path, target, dispatch)
            }
            Err(error) => {
                log::debug!("Growing MKV index unavailable: {error}");
                self.index = None;
                self.active()
                    && !self.covers(target)
                    && self.reopen_original(path, target, dispatch)
            }
        }
    }

    fn load(
        &mut self,
        mpv: &Mpv,
        path: &str,
        target: f64,
        dispatch: &mut impl FnMut(&str, &[&str]) -> bool,
    ) -> io::Result<bool> {
        let file = open_probe_file(path)?;
        let size = file.metadata()?.len();
        let identity = file_identity(&file);
        if self.attempted_size != 0 && (size < self.attempted_size || self.identity != identity) {
            if self.active() {
                let changed = self.reopen_original(path, target, dispatch);
                self.source_changed = changed;
                return Ok(changed);
            }
            self.reset();
        }
        if size < MIN_BYTES {
            return Ok(false);
        }
        let same_size = size == self.attempted_size;
        self.attempted_size = size;
        self.identity = identity;
        let mut reader = BufReader::new(file);
        // A cleanly finalized file can use its own Cues.
        let ebml = element(&mut reader, 0)?;
        let segment = element(&mut reader, ebml.bounded_end(MAX_HEADER)?)?;
        if segment.id == SEGMENT
            && self.active()
            && segment.end == Some(size)
            && has_finalized_index(&mut reader, size)
            && self.reopen_original(path, target, dispatch)
        {
            return Ok(true);
        }
        if self.covers(target) {
            return Ok(false);
        }
        if self.index.is_none() && same_size {
            return Ok(false);
        }
        if self.index.is_none() {
            self.index = Index::open(&mut reader, size)?;
        }
        let Some(index) = &mut self.index else {
            return Ok(false);
        };
        let started = std::time::Instant::now();
        let target_index = mkv_target::find(index, &mut reader, size, target);
        let (prefix, lower, upper, kind) = if let Some(anchor) = &target_index {
            log::debug!(
                "MKV Cluster discovery read {} window bytes",
                anchor.scan_bytes
            );
            let (lower, upper) = (anchor.lower, anchor.upper);
            let skip = usize::from(self.windows.len() == 16);
            let mut cues: Vec<_> = self
                .windows
                .iter()
                .skip(skip)
                .chain(std::iter::once(anchor))
                .flat_map(|window| window.cues.iter().copied())
                .collect();
            cues.sort_unstable();
            cues.dedup();
            (index.prefix(&cues), lower, upper, "targeted")
        } else {
            index.scan(&mut reader, size)?;
            if index.cues.len() < 4 || index.seconds() + 3.0 < target {
                return Ok(false);
            }
            (
                index.prefix(&index.cues),
                0.0,
                index.seconds(),
                "structural",
            )
        };
        log::debug!(
            "MKV index {kind}: {:?}, verified range {lower:.3}–{upper:.3}",
            started.elapsed()
        );
        // Playback still benefits from the platform's default read-ahead policy.
        let media = File::open(path)?;
        if file_identity(&media) != identity || media.metadata()?.len() < size {
            return Err(invalid());
        }
        if !self.registered {
            let result = unsafe {
                mpv_stream_cb_add_ro(
                    mpv.ctx.as_ptr(),
                    c"chronos-mkv".as_ptr(),
                    std::ptr::null_mut(),
                    Some(open),
                )
            };
            if result < 0 {
                return Ok(false);
            }
            self.registered = true;
        }
        let id = NEXT_VIEW.fetch_add(1, Ordering::Relaxed);
        let view = View {
            file: media,
            prefix,
            first_cluster: index.first_cluster,
            position: 0,
            source_position: None,
        };
        PENDING.lock().map_err(|_| invalid())?.insert(id, view);
        let url = format!("chronos-mkv://{id}");
        let title = std::path::Path::new(path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("Matroska");
        let start = if target_index.is_some() {
            target.min(upper)
        } else {
            target
        };
        let options = format!("start={start},force-media-title=%{}%{title}", title.len());
        if !dispatch("loadfile", &[&url, "replace", "0", &options]) {
            if let Ok(mut pending) = PENDING.lock() {
                pending.remove(&id);
            }
            return Ok(false);
        }
        if let Some(previous) = self.pending.replace(id)
            && let Ok(mut pending) = PENDING.lock()
        {
            pending.remove(&previous);
        }
        self.indexed_from = lower;
        self.indexed_until = Some(upper);
        if let Some(anchor) = target_index {
            if self.windows.len() == 16 {
                self.windows.pop_front();
            }
            self.windows.push_back(anchor);
        } else {
            self.windows.clear();
        }
        Ok(true)
    }
}

impl Drop for IndexedMkv {
    fn drop(&mut self) {
        self.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn replacing_or_truncating_a_path_invalidates_the_pending_index() -> io::Result<()> {
        let id = NEXT_VIEW.fetch_add(1, Ordering::Relaxed);
        let source =
            std::env::temp_dir().join(format!("chronos-identity-{}-{id}.mkv", std::process::id()));
        let old = source.with_extension("previous");
        let make_file = |path: &std::path::Path| -> io::Result<File> {
            let file = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .open(path)?;
            file.set_len(64)?;
            Ok(file)
        };
        let original = make_file(&source)?;
        let identity = file_identity(&original).expect("NTFS file ID");
        let mpv = Mpv::with_initializer(|init| {
            init.set_property("vo", "null")?;
            init.set_property("ao", "null")?;
            init.set_property("idle", true)
        })
        .expect("test libmpv");
        let mut index = IndexedMkv::default();
        index.attempted_size = 64;
        index.identity = Some(identity);
        index.indexed_until = Some(30.0);
        std::fs::rename(&source, &old)?;
        let replacement = make_file(&source)?;
        assert_ne!(file_identity(&replacement), Some(identity));
        let mut dispatch = |command: &str, args: &[&str]| mpv.command(command, args).is_ok();
        assert!(index.load_for_seek(&mpv, source.to_str().unwrap(), 3.0, &mut dispatch));
        assert!(index.take_source_changed());
        assert!(!index.active());
        index.attempted_size = 64;
        index.identity = file_identity(&replacement);
        index.indexed_until = Some(30.0);
        replacement.set_len(16)?;
        assert!(index.load_for_seek(&mpv, source.to_str().unwrap(), 3.0, &mut dispatch));
        assert!(index.take_source_changed());
        assert!(!index.active());
        drop(mpv);
        drop(original);
        drop(replacement);
        std::fs::remove_file(source)?;
        std::fs::remove_file(old)
    }

    #[test]
    fn closing_removes_only_its_unopened_virtual_view() -> io::Result<()> {
        let id = NEXT_VIEW.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("chronos-pending-{}-{id}.mkv", std::process::id()));
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)?;
        let mut index = IndexedMkv::default();
        index.pending = Some(id);
        PENDING.lock().unwrap().insert(
            id,
            View {
                file,
                prefix: Arc::from([]),
                first_cluster: 0,
                position: 0,
                source_position: None,
            },
        );
        index.reset();
        assert!(!PENDING.lock().unwrap().contains_key(&id));
        std::fs::remove_file(path)
    }

    #[test]
    fn encoded_cue_keeps_full_segment_relative_offset() {
        let position = (1u64 << 36) + 319;
        let index = Index {
            header: vec![0x33; 32],
            first_cluster: 32,
            segment_body: 12,
            scale: 1_000_000,
            video: 1,
            origin: Some(0),
            latest: 0,
            offset: 32,
            cues: vec![],
        };
        let prefix = index.prefix(&[(7200, position)]);
        let added = (prefix.len() - index.header.len()) as u64;
        assert!(prefix.windows(10).any(|entry| entry[0] == 0xf1
            && entry[1] == 0x88
            && entry[2..] == (position + added).to_be_bytes()));
    }
}
