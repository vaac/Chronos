use super::indexed_mkv::{MIN_BYTES, has_finalized_index, open_probe_file};
use anyhow::{Context, Result};
use eframe::egui;
use ffmpeg::format::Pixel;
use ffmpeg::software::scaling::{context::Context as Scaler, flag::Flags as ScalerFlags};
use ffmpeg_next as ffmpeg;
use std::collections::{HashMap, VecDeque};
use std::io::BufReader;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

pub struct ThumbnailManager {
    _lifetime: Arc<()>,
    request_tx: Sender<f64>,
    response_rx: Receiver<(f64, egui::ColorImage)>,
    cache: HashMap<i64, egui::TextureHandle>,
    keys_queue: VecDeque<i64>,
    last_requested: i64,
}

impl ThumbnailManager {
    pub fn new(path: String) -> Self {
        let (req_tx, req_rx) = mpsc::channel::<f64>();
        let (res_tx, res_rx) = mpsc::channel();
        let lifetime = Arc::new(());
        let worker_lifetime = Arc::downgrade(&lifetime);

        thread::spawn(move || {
            let open_input = || -> Result<_> {
                let interrupt = worker_lifetime.clone();
                let ictx = ffmpeg::format::input_with_interrupt(&path, move || {
                    interrupt.strong_count() == 0
                })
                .context("Failed to read file")?;
                let duration = ictx.duration() as f64 / ffmpeg::ffi::AV_TIME_BASE as f64;

                let video_stream = ictx
                    .streams()
                    .best(ffmpeg::media::Type::Video)
                    .context("No video stream")?;
                let stream_idx = video_stream.index();

                let context =
                    ffmpeg::codec::context::Context::from_parameters(video_stream.parameters())?;
                let decoder = context.decoder().video()?;

                let scaler = Scaler::get(
                    decoder.format(),
                    decoder.width(),
                    decoder.height(),
                    Pixel::RGB24,
                    213,
                    120, // resolution 213 * 120
                    ScalerFlags::BILINEAR,
                )?;

                Ok((ictx, stream_idx, decoder, scaler, duration))
            };

            let mut input = None;
            let mut receive_frame = ffmpeg::frame::Video::empty();
            let mut rgb_frame = ffmpeg::frame::Video::empty();
            while let Ok(mut time) = req_rx.recv() {
                while let Ok(newer_time) = req_rx.try_recv() {
                    time = newer_time;
                }
                if worker_lifetime.strong_count() == 0 {
                    break;
                }
                // Without Cues, libavformat can scan the payload on a thumbnail seek.
                // Recheck this because the active file can grow or be finalized.
                if !can_preview(&path) {
                    input = None;
                    continue;
                }
                if input.is_none() {
                    input = open_input().ok();
                }
                if let Some((ictx, stream_idx, decoder, scaler, duration)) = &mut input {
                    let requested_time = time;
                    if *duration > 0.0 && time > *duration - 0.5 {
                        time = (*duration - 0.5).max(0.0);
                    }

                    let seek_pos = (time * ffmpeg::ffi::AV_TIME_BASE as f64) as i64;
                    if ictx.seek(seek_pos, ..).is_err() {
                        continue;
                    }
                    decoder.flush();

                    let mut frame_found = false;

                    for (stream, packet) in ictx.packets() {
                        if stream.index() == *stream_idx {
                            if decoder.send_packet(&packet).is_ok() {
                                if decoder.receive_frame(&mut receive_frame).is_ok() {
                                    frame_found = true;
                                    break;
                                }
                            }
                        }
                    }

                    if frame_found {
                        if scaler.run(&receive_frame, &mut rgb_frame).is_ok() {
                            let width = 213;
                            let height = 120;
                            let stride = rgb_frame.stride(0);
                            let line_size = width * 3;
                            let data_slice = rgb_frame.data(0);
                            let mut data = Vec::with_capacity(width * height * 3);

                            if stride == line_size {
                                data.extend_from_slice(&data_slice[..line_size * height]);
                            } else {
                                for y in 0..height {
                                    let start = y * stride;
                                    let end = start + line_size;
                                    data.extend_from_slice(&data_slice[start..end]);
                                }
                            }

                            let image = egui::ColorImage::from_rgb([width, height], &data);
                            let _ = res_tx.send((requested_time, image));
                        }
                    }
                }
            }
        });

        Self {
            _lifetime: lifetime,
            request_tx: req_tx,
            response_rx: res_rx,
            cache: HashMap::new(),
            keys_queue: VecDeque::new(),
            last_requested: -100,
        }
    }

    pub fn request_thumbnail(&mut self, time: f64) {
        let key = time.round() as i64;
        if !self.cache.contains_key(&key) && self.last_requested != key {
            self.last_requested = key;
            let _ = self.request_tx.send(time);
        }
    }

    pub fn get_texture(&mut self, time: f64, ctx: &egui::Context) -> Option<egui::TextureHandle> {
        while let Ok((t, image)) = self.response_rx.try_recv() {
            let k = t.round() as i64;
            let tex = ctx.load_texture(format!("thumb_{}", k), image, egui::TextureOptions::LINEAR);

            if !self.cache.contains_key(&k) {
                self.keys_queue.push_back(k);
            }
            self.cache.insert(k, tex);

            while self.keys_queue.len() > 100 {
                if let Some(old_key) = self.keys_queue.pop_front() {
                    self.cache.remove(&old_key);
                }
            }
        }

        let key = time.round() as i64;
        self.cache.get(&key).cloned()
    }
}

fn can_preview(path: &str) -> bool {
    let local_matroska = !path.contains("://")
        && Path::new(path)
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                extension.eq_ignore_ascii_case("mkv") || extension.eq_ignore_ascii_case("webm")
            });
    if !local_matroska {
        return true;
    }
    let Ok(file) = open_probe_file(path) else {
        return false;
    };
    let Ok(metadata) = file.metadata() else {
        return false;
    };
    let size = metadata.len();
    size < MIN_BYTES || has_finalized_index(&mut BufReader::new(file), size)
}
