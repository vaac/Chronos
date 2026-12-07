use crate::config::{AppConfig, CursorMode};
use crate::ui::config_window::{ConfigWindow, key_label};
use crate::ui::log_window::LogWindow;
use crate::ui::seekbar::SeekbarWidget;
use crate::ui::toast::*;
use crate::video::mpv_manager::MpvManager;
use crate::video::mpv_texture_renderer::MpvTextureRenderer;
use crate::video::thumbnail::ThumbnailManager;
use arboard::Clipboard;
use eframe::glow;
use eframe::{Frame, egui};
use egui::Ui;
use egui_glow::CallbackFn;
use egui_phosphor::regular;
use glow::Context;
use rfd::FileDialog;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

mod chapter_controls;
use chapter_controls::ChapterControls;

pub struct App {
    chapters: ChapterControls,
    mpv: MpvManager,
    gl: Arc<Context>,
    gl_renderer: Arc<Mutex<MpvTextureRenderer>>,
    ipc_rx: std::sync::mpsc::Receiver<String>,
    config: AppConfig,
    log_window: LogWindow,
    config_window: ConfigWindow,
    thumbnail_manager: Option<ThumbnailManager>,
    clipboard: Option<Clipboard>,
    toast: Option<Toast>,
    drag_pos: Option<f64>,
    last_seek_time: f64,
    pre_maximize_rect: Option<egui::Rect>,
    cursors: BTreeMap<u32, egui::TextureHandle>,
    pre_maximize_inner_size: egui::Vec2,
    menu_h: f32,
    panel_h: f32,
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        config: AppConfig,
        initial_file: Option<String>,
        ipc_rx: std::sync::mpsc::Receiver<String>,
    ) -> Self {
        let get_proc = cc
            .get_proc_address
            .as_ref()
            .expect("eframe must be initialised with a GL context");

        Self::set_initial_visual(cc);

        let gl = cc.gl.as_ref().expect("eframe GL context unavailable");
        let gl_renderer = Arc::new(Mutex::new(MpvTextureRenderer::new(gl)));

        let mut cursors = BTreeMap::new();
        cursors.insert(
            32,
            Self::load_image(
                &cc.egui_ctx,
                "cursor_32",
                include_bytes!("../../lib/cursor/cursor32.png"),
            ),
        );
        cursors.insert(
            48,
            Self::load_image(
                &cc.egui_ctx,
                "cursor_48",
                include_bytes!("../../lib/cursor/cursor48.png"),
            ),
        );
        cursors.insert(
            64,
            Self::load_image(
                &cc.egui_ctx,
                "cursor_64",
                include_bytes!("../../lib/cursor/cursor64.png"),
            ),
        );
        cursors.insert(
            128,
            Self::load_image(
                &cc.egui_ctx,
                "cursor_128",
                include_bytes!("../../lib/cursor/cursor128.png"),
            ),
        );

        let mut app = Self {
            chapters: ChapterControls::default(),
            mpv: MpvManager::new(&**get_proc, &config, cc.egui_ctx.clone()).expect(""),
            gl: Arc::clone(gl),
            gl_renderer,
            ipc_rx,
            pre_maximize_inner_size: egui::Vec2::new(
                config.window_width as f32,
                config.window_height as f32,
            ),
            config,
            log_window: LogWindow::new(),
            config_window: ConfigWindow::default(),
            thumbnail_manager: None,
            clipboard: Clipboard::new().ok(),
            toast: None,
            drag_pos: None,
            last_seek_time: 0.0,
            pre_maximize_rect: None,
            cursors,
            menu_h: 0.0,
            panel_h: 0.0,
        };

        if let Some(initial_file) = initial_file {
            app.open(initial_file);
        }

        app
    }

    // ── Private ──────────────────────────────────────────────────────────

    fn set_initial_visual(cc: &eframe::CreationContext<'_>) {
        let mut visuals = egui::Visuals::dark();
        visuals.override_text_color = Some(egui::Color32::WHITE);
        visuals.widgets.noninteractive.bg_stroke =
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(60, 60, 60));
        visuals.panel_fill = egui::Color32::from_rgb(30, 30, 30);
        cc.egui_ctx.set_visuals(visuals);
    }

    fn load_image(ctx: &egui::Context, name: &str, image_data: &[u8]) -> egui::TextureHandle {
        let image = image::load_from_memory(image_data).unwrap().into_rgba8();
        let size = [image.width() as usize, image.height() as usize];
        let color_image =
            egui::ColorImage::from_rgba_unmultiplied(size, image.as_flat_samples().as_slice());

        ctx.load_texture(name, color_image, egui::TextureOptions::LINEAR)
    }

    fn show_toast(&mut self, text: impl Into<String>, kind: ToastKind) {
        self.toast = Some(Toast::new(text, kind));
    }

    fn open_file(&mut self) {
        if let Some(path) = FileDialog::new()
            .add_filter(
                "Video Files",
                &[
                    "mp4", "mkv", "ts", "avi", "mov", "wmv", "flv", "webm", "m4v", "mpeg", "mpg",
                    "m2ts", "mxf",
                ],
            )
            .pick_file()
        {
            let path_str = path.display().to_string();
            log::info!("Opening file: {}", path_str);

            self.open(path_str);
        }
    }

    fn open(&mut self, path: String) {
        self.thumbnail_manager = Some(ThumbnailManager::new(path.clone()));

        self.drag_pos = None;
        self.last_seek_time = 0.0;

        self.mpv.load_file(&path);
        self.open_chapters(&path);
    }

    fn capture_frame(&self) -> Option<(Vec<u8>, u32, u32)> {
        let tex_id = self.mpv.video_texture_id();

        if tex_id == 0 {
            return None;
        }

        let tex_size = self.mpv.video_size();

        self.gl_renderer
            .lock()
            .ok()
            .and_then(|r| r.capture_texture(&self.gl, tex_id, tex_size.x as u32, tex_size.y as u32))
    }

    fn save_frame_as_image(&mut self) {
        let Some((rgb_data, width, height)) = self.capture_frame() else {
            self.show_toast("Failed to capture frame", ToastKind::Error);
            return;
        };

        let was_playing = self.mpv.is_playing;

        if was_playing {
            self.mpv.set_pause(true);
        }

        let Some(path) = FileDialog::new()
            .add_filter("PNG", &["png"])
            .set_file_name("capture.png")
            .save_file()
        else {
            if was_playing {
                self.mpv.set_pause(false);
            }
            return;
        };

        let img =
            image::RgbImage::from_raw(width, height, rgb_data).expect("Failed to create image");

        if let Err(e) = img.save(&path) {
            let msg = "Save failed";
            log::error!("{}: {}", msg, e);
            self.show_toast(msg, ToastKind::Error);
        } else {
            let msg = "Saved successfully";
            log::info!("{}: {:?}", msg, path);
            self.show_toast(msg, ToastKind::Success);
        }

        if was_playing {
            self.mpv.set_pause(false);
        }
    }

    fn copy_frame_to_clipboard(&mut self) {
        let Some((rgb_data, width, height)) = self.capture_frame() else {
            self.show_toast("Failed to capture frame", ToastKind::Error);
            return;
        };

        let Some(cb) = &mut self.clipboard else {
            self.show_toast("Failed to get clipboard", ToastKind::Error);
            return;
        };

        let rgba: Vec<u8> = rgb_data
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect();

        let img = arboard::ImageData {
            width: width as usize,
            height: height as usize,
            bytes: std::borrow::Cow::Owned(rgba),
        };

        if let Err(e) = cb.set_image(img) {
            let msg = "Failed to copy to clipboard";
            log::error!("{}: {}", msg, e);
            self.show_toast(msg, ToastKind::Error);
        } else {
            let msg = "Copied to clipboard";
            log::info!("{}", msg);
            self.show_toast(msg, ToastKind::Success);
        }
    }

    fn handle_ipc(&mut self, ui: &Ui) {
        if let Ok(path) = self.ipc_rx.try_recv() {
            self.open(path);
            ui.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
    }
}

const BTN_SIZE: f32 = 16.0;
const ROW_HEIGHT: f32 = 28.0;

impl App {
    fn handle_volume_scroll(&mut self, ui: &mut Ui, response: &egui::Response) {
        if response.hovered() {
            let scroll_y = ui.input_mut(|i| {
                let mut delta = 0.0;
                i.events.retain(|e| {
                    if let egui::Event::MouseWheel { delta: d, .. } = e {
                        delta = d.y;
                        false
                    } else {
                        true
                    }
                });
                delta
            });

            if scroll_y != 0.0 {
                let step = 5;
                let delta = if scroll_y > 0.0 { step } else { -step };
                let new_vol = (self.mpv.volume as i32 + delta).clamp(0, 120);
                self.mpv.set_volume(new_vol as u32);

                if new_vol == 0 {
                    self.mpv.is_muted = true;
                } else if scroll_y > 0.0 {
                    self.mpv.is_muted = false;
                }
            }
        }
    }

    fn update(&mut self, _ui: &Ui) {
        self.mpv.update_frame();
    }

    fn update_config(&mut self, ui: &Ui) {
        let is_maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        let outer_rect = ui.input(|i| i.viewport().outer_rect);
        let inner_rect = ui.input(|i| i.viewport().inner_rect);

        if !is_maximized {
            if let (Some(outer), Some(inner)) = (outer_rect, inner_rect) {
                self.pre_maximize_rect = Some(outer);
                self.pre_maximize_inner_size = inner.size();
                self.config.window_x = outer.min.x as i32;
                self.config.window_y = outer.min.y as i32;
                self.config.window_width = inner.width() as i32;
                self.config.window_height = inner.height() as i32;
            }
        }

        if !is_maximized && self.config.is_maximized {
            if let Some(rect) = self.pre_maximize_rect {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::OuterPosition(rect.min));
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::InnerSize(
                    self.pre_maximize_inner_size,
                ));
            }
        }

        self.config.is_maximized = is_maximized;
    }

    fn handle_shortcuts(&mut self, ui: &Ui) {
        if ui.egui_wants_keyboard_input() {
            return;
        }

        if self.config_window.capturing.is_some() {
            return;
        }

        let hk = self.config.hotkeys.clone();
        let mut zoom_req: Option<f32> = None;
        ui.input(|i| {
            if i.key_pressed(hk.play_pause) {
                self.mpv.toggle_pause();
            }
            if i.key_pressed(hk.seek_backward) {
                self.mpv.seek(-5.0);
            }
            if i.key_pressed(hk.seek_forward) {
                self.mpv.seek(5.0);
            }
            if i.key_pressed(hk.seek_start) {
                self.mpv.seek_start();
            }
            if i.key_pressed(hk.seek_end) {
                self.mpv.seek_end();
            }
            if i.key_pressed(hk.frame_step) {
                self.mpv.frame_step();
            }
            if i.key_pressed(hk.frame_back_step) {
                self.mpv.frame_back_step();
            }
            if i.key_pressed(hk.seek_marker) {
                self.mpv.seek_absolute(self.mpv.marker_time);
            }
            if i.key_pressed(hk.mute) {
                self.mpv.toggle_mute();
            }

            if i.modifiers.alt && !i.modifiers.ctrl && !i.modifiers.shift {
                if i.key_pressed(hk.zoom_quarter) {
                    zoom_req = Some(0.25);
                }
                if i.key_pressed(hk.zoom_half) {
                    zoom_req = Some(0.5);
                }
                if i.key_pressed(hk.zoom_original) {
                    zoom_req = Some(1.0);
                }
                if i.key_pressed(hk.zoom_double) {
                    zoom_req = Some(2.0);
                }
            }
        });

        self.chapter_shortcuts(ui, &hk);

        if let Some(s) = zoom_req {
            self.apply_zoom_key(ui.ctx(), s);
        }
    }

    fn apply_zoom_key(&mut self, ctx: &egui::Context, scale: f32) {
        if !self.mpv.is_loaded {
            return;
        }
        let v = self.mpv.video_size();
        if v.x <= 0.0 || v.y <= 0.0 {
            return;
        }

        let (inner, outer, monitor, maximized) = ctx.input(|i| {
            let vp = i.viewport();
            (
                vp.inner_rect,
                vp.outer_rect,
                vp.monitor_size,
                vp.maximized.unwrap_or(false),
            )
        });

        let ppp = ctx.pixels_per_point();
        let ui_h = self.menu_h + self.panel_h;

        let frame = match (inner, outer) {
            (Some(i), Some(o)) => o.size() - i.size(),
            _ => egui::Vec2::ZERO,
        };

        let mut w = (v.x * scale / ppp).max(crate::window::MIN_W);
        let mut h = (v.y * scale / ppp + ui_h).max(crate::window::MIN_H);
        if let Some(m) = monitor {
            w = w.min(m.x - frame.x);
            h = h.min(m.y - frame.y);
        }
        let size = egui::vec2(w, h);

        if maximized {
            self.pre_maximize_inner_size = size;
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
    }

    fn handle_drag_and_drop(&mut self, ui: &Ui) {
        let dropped = ui.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()));

        let Some(path) = dropped else {
            return;
        };

        let path_str = path.display().to_string();
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();

        match ext.as_str() {
            "mp4" | "mkv" | "ts" | "avi" | "mov" | "wmv" | "flv" | "webm" | "m4v" | "mpeg"
            | "mpg" | "m2ts" | "mxf" => {
                log::info!("ファイルをドロップしました: {}", path_str);
                self.open(path_str);
            }
            _ => {
                let msg = format!("Unsupported file extension: {}", ext);
                log::warn!("{}", msg);
                self.show_toast(msg, ToastKind::Error);
            }
        }
    }

    fn ui_menu_bar(&mut self, ui: &mut Ui) {
        let r = egui::Panel::top("menu_bar")
            .frame(egui::Frame::NONE.fill(egui::Color32::DARK_GRAY))
            .show(ui, |ui| {
                egui::MenuBar::new().ui(ui, |ui| {
                    ui.menu_button(
                        egui::RichText::new("ファイル").color(egui::Color32::WHITE),
                        |ui| {
                            if ui.button("開く").clicked() {
                                self.open_file();
                                ui.close();
                            }
                            ui.add_enabled_ui(self.mpv.is_loaded, |ui| {
                                if ui.button("ファイルを閉じる").clicked() {
                                    self.mpv.close_file();
                                    self.chapters = ChapterControls::default();
                                    ui.close();
                                }
                            });

                            if ui.button("設定").clicked() {
                                self.config_window.open = true;
                                ui.close();
                            }

                            ui.separator();

                            if ui.button("終了").clicked() {
                                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                                ui.close();
                            }
                        },
                    );

                    self.chapter_menu(ui);
                    if ui
                        .button(egui::RichText::new("ログ").color(egui::Color32::WHITE))
                        .clicked()
                    {
                        self.log_window.toggle();
                    }
                });
            });
        self.menu_h = r.response.rect.height();
    }

    fn ui_video_area(&mut self, ui: &mut Ui) {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(egui::Color32::BLACK))
            .show(ui, |ui| {
                let tex_id = self.mpv.video_texture_id();

                let available_rect = ui.available_rect_before_wrap();

                let tex_size = self.mpv.video_size();
                let scale =
                    (available_rect.width() / tex_size.x).min(available_rect.height() / tex_size.y);
                let display_size = tex_size * scale;

                let rect = egui::Rect::from_center_size(available_rect.center(), display_size);

                let response = ui.interact(rect, ui.scope_id(), egui::Sense::click());
                if response.clicked() {
                    self.mpv.toggle_pause();
                }

                self.handle_volume_scroll(ui, &response);

                if tex_id != 0 {
                    let renderer = Arc::clone(&self.gl_renderer);
                    ui.painter().add(egui::PaintCallback {
                        rect,
                        callback: Arc::new(CallbackFn::new(move |info, painter| {
                            if let Ok(r) = renderer.lock() {
                                r.paint(painter.gl(), &info, rect, tex_id);
                            }
                        })),
                    });
                }
            });
    }

    fn ui_seekbar(&mut self, ui: &mut Ui) {
        let mut seek_request = None;
        let mut marker_request = None;
        ui.add(SeekbarWidget::new(
            &self.mpv,
            &self.chapters.store.entries,
            &mut seek_request,
            &mut marker_request,
            &mut self.thumbnail_manager,
            &mut self.drag_pos,
            &mut self.last_seek_time,
        ));

        if let Some(time) = seek_request {
            self.mpv.seek_absolute(time);
        }

        if let Some(time) = marker_request {
            self.mpv.marker_time = time;
        }
    }

    fn ui_bottom_bar(&mut self, ui: &mut Ui) {
        if ui
            .button(egui::RichText::new(regular::SKIP_BACK).size(BTN_SIZE))
            .on_hover_text(format!(
                "先頭に戻る [{}]",
                key_label(self.config.hotkeys.seek_start)
            ))
            .clicked()
        {
            self.mpv.seek_start();
        }

        if ui
            .button(egui::RichText::new(regular::REWIND).size(BTN_SIZE))
            .on_hover_text(format!(
                "5秒戻る [{}]",
                key_label(self.config.hotkeys.seek_backward)
            ))
            .clicked()
        {
            self.mpv.seek(-5.0);
        }

        let play_label = if self.mpv.is_playing {
            regular::PAUSE
        } else {
            regular::PLAY
        };

        if ui
            .button(egui::RichText::new(play_label).size(BTN_SIZE))
            .on_hover_text(format!(
                "再生/一時停止 [{}]",
                key_label(self.config.hotkeys.play_pause)
            ))
            .clicked()
        {
            self.mpv.toggle_pause();
        }

        if ui
            .button(egui::RichText::new(regular::FAST_FORWARD).size(BTN_SIZE))
            .on_hover_text(format!(
                "5秒進む [{}]",
                key_label(self.config.hotkeys.seek_forward)
            ))
            .clicked()
        {
            self.mpv.seek(5.0);
        }

        if ui
            .button(egui::RichText::new(regular::SKIP_FORWARD).size(BTN_SIZE))
            .on_hover_text(format!(
                "末尾に移動する [{}]",
                key_label(self.config.hotkeys.seek_end)
            ))
            .clicked()
        {
            self.mpv.seek_end();
        }
    }

    fn ui_volume_control(&mut self, ui: &mut Ui) {
        let mute_label = if self.mpv.is_muted || self.mpv.volume == 0 {
            regular::SPEAKER_SIMPLE_SLASH
        } else {
            regular::SPEAKER_HIGH
        };

        if ui
            .button(egui::RichText::new(mute_label).size(BTN_SIZE))
            .on_hover_text(format!(
                "ミュート [{}]",
                key_label(self.config.hotkeys.mute)
            ))
            .clicked()
        {
            self.mpv.toggle_mute();
        }

        let mut display_vol = if self.mpv.is_muted {
            0u32
        } else {
            self.mpv.volume
        };
        let vol_slider = egui::Slider::new(&mut display_vol, 0..=100)
            .text(egui::RichText::new("%").color(egui::Color32::WHITE));
        let response = ui.add(vol_slider);

        if response.changed() {
            self.mpv.set_mute(false);
            self.mpv.is_muted = false;
            self.mpv.set_volume(display_vol);
        }

        self.handle_volume_scroll(ui, &response);
    }

    fn ui_diff_control(&mut self, ui: &mut Ui) {
        ui.set_height(ROW_HEIGHT);

        if ui
            .button(egui::RichText::new(regular::MAP_PIN_SIMPLE).size(BTN_SIZE))
            .on_hover_text("始点を設定")
            .clicked()
        {
            self.mpv.marker_time = self.mpv.current_time;
        }

        let diff = (self.mpv.current_time - self.mpv.marker_time).abs();
        let mins = (diff / 60.0).floor() as u32;
        let secs = diff % 60.0;
        ui.label(
            egui::RichText::new(format!(
                "差分: {:02}分{:04.1}秒 ({:06.1}秒)",
                mins, secs, diff
            ))
            .text_style(egui::TextStyle::Monospace)
            .size(BTN_SIZE)
            .color(egui::Color32::WHITE),
        );
    }

    fn ui_capture_control(&mut self, ui: &mut Ui) {
        if ui
            .button(egui::RichText::new(regular::CAMERA).size(BTN_SIZE))
            .on_hover_text("現在のフレームを保存")
            .clicked()
        {
            self.save_frame_as_image();
        }
        if ui
            .button(egui::RichText::new(regular::CLIPBOARD).size(BTN_SIZE))
            .on_hover_text("現在のフレームをクリップボードにコピー")
            .clicked()
        {
            self.copy_frame_to_clipboard();
        }
    }

    fn ui_convenient_buttons(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.spacing_mut().button_padding = egui::vec2(4.0, 2.0);
        let button = egui::Button::new(egui::RichText::new("f").size(BTN_SIZE))
            .min_size(egui::vec2(24.0, 24.0));

        let response = ui
            .add(button)
            .on_hover_text("左クリック: 1f戻る / 右クリック: 1f進む");

        if response.clicked() {
            self.mpv.frame_back_step();
        }

        if response.secondary_clicked() {
            self.mpv.frame_step();
        }

        let steps: &[f64] = &[10.0, 15.0, 30.0, 60.0, 90.0, 120.0, 180.0, 270.0];

        for &step in steps {
            let label = format!("{}", step as i64);
            let hover = format!(
                "左クリック: {}秒戻る / 右クリック: {}秒進む",
                step as i64, step as i64
            );
            let response = ui
                .button(egui::RichText::new(label).size(BTN_SIZE))
                .on_hover_text(hover);

            if response.clicked() {
                self.mpv.seek(-step);
            }
            if response.secondary_clicked() {
                self.mpv.seek(step);
            }
        }
    }

    fn ui_time_view(&mut self, ui: &mut Ui) {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let cur = self.mpv.current_time;
            let dur = self.mpv.duration;

            let fmt_time = |t: f64| -> String {
                let h = (t / 3600.0).floor() as u32;
                let m = ((t % 3600.0) / 60.0).floor() as u32;
                let s = t % 60.0;
                if h > 0 {
                    format!("{:02}:{:02}:{:05.2}", h, m, s)
                } else {
                    format!("{:02}:{:05.2}", m, s)
                }
            };

            egui::Frame::NONE
                .fill(egui::Color32::GRAY)
                .corner_radius(8.0)
                .inner_margin(egui::Margin::symmetric(5, 2))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(format!("{} / {}", fmt_time(cur), fmt_time(dur)))
                            .size(BTN_SIZE * 1.5)
                            .color(egui::Color32::WHITE),
                    )
                });
        });
    }

    fn ui_control_panel(&mut self, ui: &mut Ui) {
        let r = egui::Panel::bottom("control_panel")
            .frame(egui::Frame::NONE.fill(egui::Color32::DARK_GRAY))
            .show(ui, |ui| {
                egui::Frame::NONE
                    .inner_margin(egui::Margin {
                        left: 8,
                        right: 8,
                        top: 0,
                        bottom: 4,
                    })
                    .show(ui, |ui| {
                        let loaded = self.mpv.is_loaded;

                        ui.add_enabled_ui(loaded, |ui| self.ui_seekbar(ui));

                        ui.horizontal(|ui| {
                            ui.add_enabled_ui(loaded, |ui| self.ui_bottom_bar(ui));
                            ui.separator();
                            self.ui_volume_control(ui);
                            self.ui_time_view(ui);
                        });

                        ui.horizontal(|ui| {
                            ui.add_enabled_ui(loaded, |ui| self.ui_diff_control(ui));
                            ui.separator();
                            ui.add_enabled_ui(loaded, |ui| self.ui_capture_control(ui));
                            ui.separator();
                            ui.add_enabled_ui(loaded, |ui| self.ui_convenient_buttons(ui));
                        });
                        ui.separator();
                        self.chapter_panel(ui);
                    });
            });
        self.panel_h = r.response.rect.height();
    }

    fn ui_open_log_window(&mut self, ui: &mut Ui) {
        if self.log_window.open {
            ui.show_viewport_immediate(
                egui::ViewportId::from_hash_of("log_window"),
                egui::ViewportBuilder::default()
                    .with_title("Chronos - Log")
                    .with_min_inner_size([700.0, 400.0]),
                |ctx, class| {
                    assert!(class == egui::ViewportClass::Immediate);

                    egui::CentralPanel::default().show(ctx, |ui| {
                        self.log_window.ui_content(ui);
                    });

                    if ctx.input(|i| i.viewport().close_requested()) {
                        self.log_window.open = false;
                    }
                },
            );
        }
    }

    fn ui_open_settings_window(&mut self, ui: &mut Ui) {
        self.config_window.show(ui, &mut self.config);
    }

    fn ui_show_toast(&mut self, ui: &mut Ui) {
        if let Some(toast) = &self.toast {
            if toast.start_time.elapsed().as_secs_f32() > 3.0 {
                self.toast = None;
            } else {
                toast.show(ui);
            }
        }
    }

    fn draw_software_cursor(&self, ui: &Ui) {
        if self.config.cursor_mode != CursorMode::Software {
            return;
        }
        let Some(mouse_pos) = ui
            .pointer_latest_pos()
            .filter(|pos| ui.ctx().content_rect().contains(*pos))
        else {
            return;
        };
        let base_size = 32.0;
        let target_pixels = (base_size * ui.pixels_per_point()).round() as u32;
        let Some((_, texture)) = self
            .cursors
            .iter()
            .min_by_key(|(size, _)| size.abs_diff(target_pixels))
        else {
            return;
        };

        // Pointer input must schedule a new software-cursor paint even
        // when a paused player has no frame to present.
        if ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
            ui.request_repaint();
        }
        ui.set_cursor_icon(egui::CursorIcon::None);
        let painter = ui.layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            ui.make_persistent_id("software_cursor_layer"),
        ));
        painter.image(
            texture.id(),
            egui::Rect::from_min_size(mouse_pos, egui::Vec2::splat(base_size)),
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    }
}

// ── eframe::App ───────────────────────────────────────────────────────────────

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut Frame) {
        self.update_config(ui);

        self.handle_ipc(ui);

        self.handle_drag_and_drop(ui);

        self.update(ui);
        self.handle_shortcuts(ui);

        self.ui_menu_bar(ui);

        self.ui_control_panel(ui);

        self.ui_video_area(ui);

        self.ui_show_toast(ui);

        self.ui_open_log_window(ui);

        self.ui_open_settings_window(ui);
        self.chapter_window(ui);

        self.draw_software_cursor(ui);

        // Poll low-frequency updates such as forwarded files and recording duration.
        // Pointer input and mpv frame notifications wake the UI independently.
        ui.request_repaint_after(std::time::Duration::from_millis(100));
    }

    fn on_exit(&mut self, gl: Option<&Context>) {
        if let Some(gl) = gl {
            if let Ok(mut r) = self.gl_renderer.lock() {
                r.destroy(gl);
            }
        }

        self.config.volume = self.mpv.volume;
        if let Err(e) = self.config.save() {
            log::error!("Couldn't save config file: {:?}", e);
        }
    }
}
