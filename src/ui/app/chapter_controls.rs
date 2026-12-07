use super::{App, ToastKind, key_label};
use crate::chapters::{Chapter, Chapters, SeekAnchor, canonical_time_ms};
use crate::config::HotkeyConfig;
use egui::{Button, Key, RichText, Ui};
use std::path::Path;

#[derive(Default)]
pub(super) struct ChapterControls {
    pub(super) store: Chapters,
    open: bool,
    selected: Option<u64>,
    editing: Option<(u64, String)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Control {
    List,
    Add,
    Previous,
    Next,
    SetChapterStart,
    ToggleRange,
    SetCurrentStart,
}

impl Control {
    const ALL: [Self; 7] = [
        Self::List,
        Self::Add,
        Self::Previous,
        Self::Next,
        Self::SetChapterStart,
        Self::ToggleRange,
        Self::SetCurrentStart,
    ];

    fn labels(self) -> (&'static str, &'static str) {
        match self {
            Self::List => ("Chapters", "Chapter List"),
            Self::Add => ("Add", "Add Chapter"),
            Self::Previous => ("Prev", "Previous Chapter"),
            Self::Next => ("Next", "Next Chapter"),
            Self::SetChapterStart => ("Set Chapter Start", "Set Selected Chapter as Seek Start"),
            Self::ToggleRange => ("Seek Range", "Toggle Seek Range"),
            Self::SetCurrentStart => ("Set Current Start", "Set Current Position as Seek Start"),
        }
    }

    fn key(self, keys: &HotkeyConfig) -> Key {
        match self {
            Self::List => keys.open_chapters,
            Self::Add => keys.add_chapter,
            Self::Previous => keys.previous_chapter,
            Self::Next => keys.next_chapter,
            Self::SetChapterStart => keys.set_selected_seek_start,
            Self::ToggleRange => keys.toggle_chapter_range,
            Self::SetCurrentStart => keys.set_current_seek_start,
        }
    }
}

enum Action {
    Go(u64),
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

    fn chapter_position(&self) -> Option<f64> {
        self.drag_pos
            .is_none()
            .then(|| self.mpv.valid_position())
            .flatten()
    }

    fn add_chapter(&mut self) {
        let Some(position) = self.chapter_position() else {
            return;
        };
        let time_ms = canonical_time_ms(position);
        let mut entries = self.chapters.store.entries.clone();
        if entries.iter().any(|c| c.time_ms == time_ms) {
            self.show_toast("A chapter already exists here", ToastKind::Info);
            return;
        }
        let name = format!("Chapter {}", entries.len() + 1);
        entries.push(Chapter { time_ms, name });
        if self.save_chapters(entries) {
            self.mpv.seek_start.promote_chapter(time_ms);
            self.show_toast("Chapter added", ToastKind::Success);
        }
    }

    fn adjacent_chapter(&self, forward: bool) -> Option<&Chapter> {
        let current = canonical_time_ms(self.mpv.current_time);
        let mut in_range = self
            .chapters
            .store
            .entries
            .iter()
            .filter(|c| self.mpv.seek_start.chapter_visible(c.time_ms, true));
        if forward {
            in_range.find(|c| c.time_ms > current)
        } else {
            in_range.rev().find(|c| c.time_ms < current)
        }
    }

    fn activate_start(&mut self, anchor: SeekAnchor, position: Option<f64>) {
        self.drag_pos = None;
        self.mpv.seek_start.activate(anchor);
        if position
            .or_else(|| self.mpv.valid_position())
            .is_none_or(|position| canonical_time_ms(position) < anchor.time_ms())
        {
            self.mpv.seek_absolute(anchor.seconds());
        }
    }

    fn select_chapter_start(&mut self, ms: u64, position: Option<f64>) {
        self.chapters.selected = Some(ms);
        self.activate_start(SeekAnchor::Chapter(ms), position);
    }

    fn toggle_chapter_range(&mut self) {
        self.drag_pos = None;
        if self.mpv.seek_start.active().is_some() {
            self.mpv.seek_start.disable();
        } else if let Some(anchor) = self.mpv.seek_start.remembered() {
            self.activate_start(anchor, None);
        } else {
            self.chapters.open = true;
            self.show_toast("Choose Set Start in the chapter list", ToastKind::Info);
        }
    }

    fn chapter_control_enabled(&self, control: Control) -> bool {
        if !self.mpv.is_loaded {
            return false;
        }
        match control {
            Control::Add => self.chapters.store.available() && self.chapter_position().is_some(),
            Control::Previous => self.adjacent_chapter(false).is_some(),
            Control::Next => self.adjacent_chapter(true).is_some(),
            Control::SetCurrentStart => self.chapter_position().is_some(),
            _ => true,
        }
    }

    fn run_chapter_control(&mut self, control: Control) {
        if !self.chapter_control_enabled(control) {
            return;
        }
        match control {
            Control::List => self.chapters.open = !self.chapters.open,
            Control::Add => self.add_chapter(),
            Control::Previous | Control::Next => {
                if let Some(chapter) = self.adjacent_chapter(control == Control::Next) {
                    self.mpv.seek_absolute(chapter.seconds());
                }
            }
            Control::SetChapterStart => {
                if let Some(ms) = self.chapters.selected.filter(|&ms| {
                    self.mpv
                        .seek_start
                        .chapter_visible(ms, self.config.hide_chapters_before_start)
                }) {
                    self.select_chapter_start(ms, None);
                } else {
                    self.chapters.open = true;
                }
            }
            Control::ToggleRange => self.toggle_chapter_range(),
            Control::SetCurrentStart => {
                if let Some(position) = self.chapter_position() {
                    match SeekAnchor::at_position(position, &self.chapters.store.entries) {
                        SeekAnchor::Chapter(ms) => self.select_chapter_start(ms, Some(position)),
                        anchor => self.activate_start(anchor, Some(position)),
                    }
                }
            }
        }
    }

    pub(super) fn chapter_shortcuts(&mut self, ui: &Ui, keys: &HotkeyConfig) {
        let pressed =
            ui.input(|input| Control::ALL.map(|control| input.key_pressed(control.key(keys))));
        for (control, pressed) in Control::ALL.into_iter().zip(pressed) {
            if pressed {
                self.run_chapter_control(control);
            }
        }
    }

    fn chapter_button(&mut self, ui: &mut Ui, control: Control, compact: bool) -> bool {
        let (short, label) = control.labels();
        let key = key_label(control.key(&self.config.hotkeys));
        let selected = match control {
            Control::List => self.chapters.open,
            Control::ToggleRange => self.mpv.seek_start.active().is_some(),
            _ => false,
        };
        if ui
            .add_enabled(
                self.chapter_control_enabled(control),
                Button::new(if compact { short } else { label }).selected(selected),
            )
            .on_hover_text(format!("{label} [{key}]"))
            .clicked()
        {
            self.run_chapter_control(control);
            true
        } else {
            false
        }
    }

    pub(super) fn chapter_panel(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            for control in Control::ALL {
                self.chapter_button(ui, control, true);
            }
        });
    }

    pub(super) fn chapter_menu(&mut self, ui: &mut Ui) {
        ui.menu_button("Chapters", |ui| {
            for control in Control::ALL {
                if self.chapter_button(ui, control, false) {
                    ui.close();
                }
            }
        });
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
                ui.horizontal_wrapped(|ui| {
                    self.chapter_button(ui, Control::Add, false);
                    self.chapter_button(ui, Control::ToggleRange, false);
                });
                let active = self.mpv.seek_start.active();
                if let Some(SeekAnchor::Position(ms)) = active {
                    ui.strong(format!(
                        "Seek Start: {} (Current Position)",
                        format_time(ms)
                    ));
                }
                egui::ScrollArea::vertical()
                    .max_height(420.0)
                    .show(ui, |ui| {
                        let mut has_visible = false;
                        for chapter in &self.chapters.store.entries {
                            let ms = chapter.time_ms;
                            if !self
                                .mpv
                                .seek_start
                                .chapter_visible(ms, self.config.hide_chapters_before_start)
                            {
                                continue;
                            }
                            has_visible = true;
                            let is_start = active == Some(SeekAnchor::Chapter(ms));
                            ui.push_id(ms, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    let time = format_time(ms);
                                    let time = if is_start {
                                        RichText::new(time).strong()
                                    } else {
                                        RichText::new(time)
                                    };
                                    let earlier =
                                        active.is_some_and(|anchor| ms < anchor.time_ms());
                                    if ui
                                        .button(time)
                                        .on_hover_text(if earlier {
                                            "Disable range and go to chapter"
                                        } else {
                                            "Go to chapter"
                                        })
                                        .clicked()
                                    {
                                        action = Some(Action::Go(ms));
                                    }
                                    if is_start {
                                        ui.label(
                                            RichText::new("Seek Start")
                                                .strong()
                                                .background_color(ui.visuals().selection.bg_fill),
                                        );
                                    }
                                    if let Some((_, draft)) =
                                        self.chapters.editing.as_mut().filter(|(id, _)| *id == ms)
                                    {
                                        ui.text_edit_singleline(draft);
                                        if ui
                                            .add_enabled(
                                                !draft.trim().is_empty(),
                                                Button::new("Save"),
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
                                        let name = RichText::new(&chapter.name);
                                        if ui
                                            .selectable_label(
                                                self.chapters.selected == Some(ms),
                                                if is_start { name.strong() } else { name },
                                            )
                                            .on_hover_text("Select chapter")
                                            .clicked()
                                        {
                                            self.chapters.selected = Some(ms);
                                        }
                                        if ui.button("Rename").clicked() {
                                            self.chapters.editing =
                                                Some((ms, chapter.name.clone()));
                                        }
                                        if ui.button("Set Start").clicked() {
                                            action = Some(Action::Start(ms));
                                        }
                                        if ui.button("Delete").clicked() {
                                            action = Some(Action::Delete(ms));
                                        }
                                    }
                                });
                            });
                        }
                        if !has_visible {
                            ui.label(if self.chapters.store.entries.is_empty() {
                                "No chapters"
                            } else {
                                "No chapters in the active seek range"
                            });
                        }
                    });
            });
        self.chapters.open = open;
        match action {
            Some(Action::Go(ms)) => {
                if self
                    .mpv
                    .seek_start
                    .active()
                    .is_some_and(|anchor| ms < anchor.time_ms())
                {
                    self.mpv.seek_start.disable();
                    self.drag_pos = None;
                }
                self.chapters.selected = Some(ms);
                self.mpv.seek_absolute(SeekAnchor::Chapter(ms).seconds());
            }
            Some(Action::Start(ms)) => self.select_chapter_start(ms, None),
            Some(Action::Delete(ms)) => {
                let mut entries = self.chapters.store.entries.clone();
                entries.retain(|c| c.time_ms != ms);
                if self.save_chapters(entries) {
                    if self.chapters.selected == Some(ms) {
                        self.chapters.selected = None;
                    }
                    if self.mpv.seek_start.active() == Some(SeekAnchor::Chapter(ms)) {
                        self.drag_pos = None;
                    }
                    self.mpv.seek_start.remove_chapter(ms);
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

fn format_time(ms: u64) -> String {
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        ms / 3600000,
        ms / 60000 % 60,
        ms / 1000 % 60,
        ms % 1000
    )
}
