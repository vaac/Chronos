use super::{App, ToastKind};
use crate::chapters::{Chapter, Chapters};
use egui::Ui;
use std::path::Path;

#[derive(Default)]
pub(super) struct ChapterControls {
    pub(super) store: Chapters,
    open: bool,
    selected_start: Option<u64>,
    editing: Option<(u64, String)>,
}

enum Action {
    Go(f64),
    Start(u64),
    Delete(u64),
    Rename(u64, String),
}

impl App {
    pub(super) fn open_chapters(&mut self, path: &str) {
        self.chapters = ChapterControls::default();
        if path.contains("://") {
            return;
        }
        match Chapters::open(Path::new(path)) {
            Ok(store) => self.chapters.store = store,
            Err(e) => self.show_toast(format!("Cannot load chapters: {e:#}"), ToastKind::Error),
        }
    }

    fn save_chapters(&mut self, entries: Vec<Chapter>) -> bool {
        if let Err(e) = self.chapters.store.save(entries) {
            self.show_toast(format!("Cannot save chapters: {e:#}"), ToastKind::Error);
            return false;
        }
        true
    }

    pub(super) fn add_chapter(&mut self) {
        let time_ms = (self.mpv.current_time * 1000.0).round() as u64;
        let mut entries = self.chapters.store.entries.clone();
        if entries.iter().any(|c| c.time_ms == time_ms) {
            self.show_toast("A chapter already exists here", ToastKind::Info);
            return;
        }
        let name = format!("Chapter {}", entries.len() + 1);
        entries.push(Chapter { time_ms, name });
        if self.save_chapters(entries) {
            self.show_toast("Chapter added", ToastKind::Success);
        }
    }

    pub(super) fn navigate_chapter(&self, forward: bool) {
        let current = (self.mpv.current_time * 1000.0).round() as u64;
        let mut visible = self
            .chapters
            .store
            .entries
            .iter()
            .filter(|c| c.seconds() >= self.mpv.range_start.unwrap_or(0.0));
        let chapter = if forward {
            visible.find(|c| c.time_ms > current)
        } else {
            visible.rev().find(|c| c.time_ms < current)
        };
        if let Some(chapter) = chapter {
            self.mpv.seek_absolute(chapter.seconds());
        }
    }

    fn activate_start(&mut self, time_ms: u64) {
        let start = time_ms as f64 / 1000.0;
        self.chapters.selected_start = Some(time_ms);
        self.drag_pos = None;
        self.mpv.range_start = Some(start);
        if self.mpv.current_time < start {
            self.mpv.seek_absolute(start);
        }
    }

    pub(super) fn toggle_chapter_range(&mut self) {
        self.drag_pos = None;
        if self.mpv.range_start.take().is_some() {
            return;
        }
        if let Some(start) = self.chapters.selected_start {
            self.activate_start(start);
        } else {
            self.chapters.open = true;
            self.show_toast("Choose Set Start in the chapter list", ToastKind::Info);
        }
    }

    pub(super) fn chapter_menu(&mut self, ui: &mut Ui) {
        ui.add_enabled_ui(
            self.mpv.is_loaded && self.chapters.store.available(),
            |ui| {
                ui.menu_button("Chapters", |ui| {
                    if ui.button("Add Chapter").clicked() {
                        self.add_chapter();
                        ui.close();
                    }
                    if ui.button("Previous Chapter").clicked() {
                        self.navigate_chapter(false);
                        ui.close();
                    }
                    if ui.button("Next Chapter").clicked() {
                        self.navigate_chapter(true);
                        ui.close();
                    }
                    if ui.button("Chapter List").clicked() {
                        self.chapters.open = true;
                        ui.close();
                    }
                    let mut enabled = self.mpv.range_start.is_some();
                    if ui
                        .checkbox(&mut enabled, "Chapter-based Seek Range")
                        .changed()
                    {
                        self.toggle_chapter_range();
                        ui.close();
                    }
                });
            },
        );
    }

    pub(super) fn chapter_window(&mut self, ui: &mut Ui) {
        if !self.chapters.open {
            return;
        }
        let mut open = true;
        let mut action = None;
        egui::Window::new("Chapter List")
            .open(&mut open)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("Add Chapter").clicked() {
                        self.add_chapter();
                    }
                    let mut enabled = self.mpv.range_start.is_some();
                    if ui
                        .checkbox(&mut enabled, "Chapter-based Seek Range")
                        .changed()
                    {
                        self.toggle_chapter_range();
                    }
                });
                egui::ScrollArea::vertical()
                    .max_height(420.0)
                    .show(ui, |ui| {
                        for chapter in &self.chapters.store.entries {
                            ui.push_id(chapter.time_ms, |ui| {
                                ui.horizontal(|ui| {
                                    let ms = chapter.time_ms;
                                    let time = format!(
                                        "{:02}:{:02}:{:02}.{:03}",
                                        ms / 3600000,
                                        ms / 60000 % 60,
                                        ms / 1000 % 60,
                                        ms % 1000
                                    );
                                    let outside = self
                                        .mpv
                                        .range_start
                                        .is_some_and(|start| chapter.seconds() < start);
                                    if ui
                                        .button(time)
                                        .on_hover_text(if outside {
                                            "Disable range and go to chapter"
                                        } else {
                                            "Go to chapter"
                                        })
                                        .clicked()
                                    {
                                        action = Some(Action::Go(chapter.seconds()));
                                    }
                                    if let Some((_, draft)) =
                                        self.chapters.editing.as_mut().filter(|(id, _)| *id == ms)
                                    {
                                        ui.text_edit_singleline(draft);
                                        if ui
                                            .add_enabled(
                                                !draft.trim().is_empty(),
                                                egui::Button::new("Save"),
                                            )
                                            .clicked()
                                        {
                                            action =
                                                Some(Action::Rename(ms, draft.trim().to_owned()));
                                        }
                                        if ui.button("Cancel").clicked() {
                                            self.chapters.editing = None;
                                        }
                                    } else {
                                        ui.label(&chapter.name);
                                        if ui.button("Rename").clicked() {
                                            self.chapters.editing =
                                                Some((ms, chapter.name.clone()));
                                        }
                                        if ui
                                            .selectable_label(
                                                self.chapters.selected_start == Some(ms),
                                                "Set Start",
                                            )
                                            .clicked()
                                        {
                                            action = Some(Action::Start(ms));
                                        }
                                        if ui.button("Delete").clicked() {
                                            action = Some(Action::Delete(ms));
                                        }
                                    }
                                })
                            });
                        }
                    });
            });
        self.chapters.open = open;
        match action {
            Some(Action::Go(t)) => {
                if self.mpv.range_start.is_some_and(|start| t < start) {
                    self.mpv.range_start = None;
                }
                self.mpv.seek_absolute(t);
            }
            Some(Action::Start(ms)) => self.activate_start(ms),
            Some(Action::Delete(ms)) => {
                let mut entries = self.chapters.store.entries.clone();
                entries.retain(|c| c.time_ms != ms);
                if self.save_chapters(entries) && self.chapters.selected_start == Some(ms) {
                    self.chapters.selected_start = None;
                    self.mpv.range_start = None;
                }
            }
            Some(Action::Rename(ms, name)) => {
                let mut entries = self.chapters.store.entries.clone();
                if let Some(c) = entries.iter_mut().find(|c| c.time_ms == ms) {
                    c.name = name;
                    if self.save_chapters(entries) {
                        self.chapters.editing = None;
                    }
                }
            }
            None => {}
        }
    }
}
