use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

const CONFIG_FILE: &str = "config.json";

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct HotkeyConfig {
    #[serde(default = "hotkey_set_current_seek_start")]
    pub set_current_seek_start: egui::Key,
    #[serde(default = "hotkey_set_selected_seek_start")]
    pub set_selected_seek_start: egui::Key,
    #[serde(default = "hotkey_open_chapters")]
    pub open_chapters: egui::Key,
    #[serde(default = "hotkey_toggle_chapter_range")]
    pub toggle_chapter_range: egui::Key,
    #[serde(default = "hotkey_next_chapter")]
    pub next_chapter: egui::Key,
    #[serde(default = "hotkey_previous_chapter")]
    pub previous_chapter: egui::Key,
    #[serde(default = "hotkey_add_chapter")]
    pub add_chapter: egui::Key,
    #[serde(default = "hotkey_play_pause")]
    pub play_pause: egui::Key,
    #[serde(default = "hotkey_seek_backward")]
    pub seek_backward: egui::Key,
    #[serde(default = "hotkey_seek_forward")]
    pub seek_forward: egui::Key,
    #[serde(default = "hotkey_seek_start")]
    pub seek_start: egui::Key,
    #[serde(default = "hotkey_seek_end")]
    pub seek_end: egui::Key,
    #[serde(default = "hotkey_frame_step")]
    pub frame_step: egui::Key,
    #[serde(default = "hotkey_frame_back_step")]
    pub frame_back_step: egui::Key,
    #[serde(default = "hotkey_seek_marker")]
    pub seek_marker: egui::Key,
    #[serde(default = "hotkey_mute")]
    pub mute: egui::Key,
    #[serde(default = "hotkey_zoom_quarter")]
    pub zoom_quarter: egui::Key,
    #[serde(default = "hotkey_zoom_half")]
    pub zoom_half: egui::Key,
    #[serde(default = "hotkey_zoom_original")]
    pub zoom_original: egui::Key,
    #[serde(default = "hotkey_zoom_double")]
    pub zoom_double: egui::Key,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            open_chapters: hotkey_open_chapters(),
            set_selected_seek_start: hotkey_set_selected_seek_start(),
            set_current_seek_start: hotkey_set_current_seek_start(),
            add_chapter: hotkey_add_chapter(),
            previous_chapter: hotkey_previous_chapter(),
            next_chapter: hotkey_next_chapter(),
            toggle_chapter_range: hotkey_toggle_chapter_range(),
            play_pause: hotkey_play_pause(),
            seek_backward: hotkey_seek_backward(),
            seek_forward: hotkey_seek_forward(),
            seek_start: hotkey_seek_start(),
            seek_end: hotkey_seek_end(),
            frame_step: hotkey_frame_step(),
            frame_back_step: hotkey_frame_back_step(),
            seek_marker: hotkey_seek_marker(),
            mute: hotkey_mute(),
            zoom_quarter: hotkey_zoom_quarter(),
            zoom_half: hotkey_zoom_half(),
            zoom_original: hotkey_zoom_original(),
            zoom_double: hotkey_zoom_double(),
        }
    }
}

fn hotkey_open_chapters() -> egui::Key {
    egui::Key::L
}

fn hotkey_set_selected_seek_start() -> egui::Key {
    egui::Key::B
}

fn hotkey_set_current_seek_start() -> egui::Key {
    egui::Key::S
}

fn hotkey_add_chapter() -> egui::Key {
    egui::Key::C
}
fn hotkey_previous_chapter() -> egui::Key {
    egui::Key::PageUp
}
fn hotkey_next_chapter() -> egui::Key {
    egui::Key::PageDown
}
fn hotkey_toggle_chapter_range() -> egui::Key {
    egui::Key::R
}
fn hotkey_play_pause() -> egui::Key {
    egui::Key::Space
}
fn hotkey_seek_backward() -> egui::Key {
    egui::Key::ArrowLeft
}
fn hotkey_seek_forward() -> egui::Key {
    egui::Key::ArrowRight
}
fn hotkey_seek_start() -> egui::Key {
    egui::Key::Home
}
fn hotkey_seek_end() -> egui::Key {
    egui::Key::End
}
fn hotkey_frame_step() -> egui::Key {
    egui::Key::Period
}
fn hotkey_frame_back_step() -> egui::Key {
    egui::Key::Comma
}
fn hotkey_seek_marker() -> egui::Key {
    egui::Key::Z
}
fn hotkey_mute() -> egui::Key {
    egui::Key::M
}
fn hotkey_zoom_quarter() -> egui::Key {
    egui::Key::Num1
}
fn hotkey_zoom_half() -> egui::Key {
    egui::Key::Num2
}
fn hotkey_zoom_original() -> egui::Key {
    egui::Key::Num3
}
fn hotkey_zoom_double() -> egui::Key {
    egui::Key::Num4
}

#[derive(Debug, Default, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CursorMode {
    #[default]
    System,
    Software,
}

impl CursorMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System Cursor",
            Self::Software => "Software Cursor",
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AppConfig {
    #[serde(default = "window_x")]
    pub window_x: i32,
    #[serde(default = "window_y")]
    pub window_y: i32,
    #[serde(default = "window_width")]
    pub window_width: i32,
    #[serde(default = "window_height")]
    pub window_height: i32,
    #[serde(default)]
    pub is_maximized: bool,
    #[serde(default = "volume")]
    pub volume: u32,
    #[serde(default)]
    pub cursor_mode: CursorMode,
    #[serde(default)]
    pub hide_chapters_before_start: bool,
    #[serde(default)]
    pub hotkeys: HotkeyConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            window_x: window_x(),
            window_y: window_y(),
            window_width: window_width(),
            window_height: window_height(),
            is_maximized: false,
            volume: volume(),
            cursor_mode: CursorMode::default(),
            hide_chapters_before_start: false,
            hotkeys: HotkeyConfig::default(),
        }
    }
}

fn window_x() -> i32 {
    100
}
fn window_y() -> i32 {
    100
}
fn window_width() -> i32 {
    1300
}
fn window_height() -> i32 {
    900
}
fn volume() -> u32 {
    40
}

fn config_path() -> Result<PathBuf> {
    Ok(crate::app_paths::data_directory()?.join(CONFIG_FILE))
}

impl AppConfig {
    pub fn load() -> (Self, bool) {
        match Self::load_inner() {
            Ok(config) => (config, true),
            Err(e) => {
                log::warn!("Failed to load config, using default values: {}", e);
                (Self::default(), false)
            }
        }
    }

    fn load_inner() -> Result<Self> {
        let path = config_path()?;
        if !path.exists() {
            return Err(anyhow::anyhow!("config not found"));
        }
        let data = fs::read_to_string(&path).context("Failed to read config.json")?;
        let config = Self::parse(&data).context("Failed to parse config.json")?;
        Ok(config)
    }

    fn parse(data: &str) -> Result<Self> {
        let mut json: serde_json::Value = serde_json::from_str(data)?;
        if let Some(keys) = json.get_mut("hotkeys").and_then(|v| v.as_object_mut()) {
            // A legacy profile may already use one of the new chapter defaults.
            let mut used: Vec<egui::Key> = keys
                .values()
                .filter_map(|v| serde_json::from_value(v.clone()).ok())
                .collect();
            for (name, default) in [
                ("open_chapters", hotkey_open_chapters()),
                ("set_selected_seek_start", hotkey_set_selected_seek_start()),
                ("set_current_seek_start", hotkey_set_current_seek_start()),
                ("add_chapter", hotkey_add_chapter()),
                ("previous_chapter", hotkey_previous_chapter()),
                ("next_chapter", hotkey_next_chapter()),
                ("toggle_chapter_range", hotkey_toggle_chapter_range()),
            ] {
                if keys.contains_key(name) {
                    continue;
                }
                let key = std::iter::once(default)
                    .chain([
                        egui::Key::F5,
                        egui::Key::F6,
                        egui::Key::F7,
                        egui::Key::F8,
                        egui::Key::F9,
                        egui::Key::F10,
                        egui::Key::F11,
                        egui::Key::F12,
                    ])
                    .chain(egui::Key::ALL.iter().copied())
                    .find(|key| !used.contains(key))
                    .unwrap_or(default);
                keys.insert(name.to_owned(), serde_json::to_value(key)?);
                used.push(key);
            }
        }
        Ok(serde_json::from_value(json)?)
    }

    pub fn save(&self) -> Result<()> {
        let path = config_path()?;
        let data = serde_json::to_string_pretty(self).context("Failed to serialize config")?;
        fs::write(path, data).context("Failed to write config.json")?;
        Ok(())
    }
}

#[cfg(test)]
mod chapter_shortcut_tests {
    use super::*;

    #[test]
    fn preserve_custom_keys_when_adding_chapter_defaults() {
        let config =
            AppConfig::parse(r#"{"hotkeys":{"mute":"C","add_chapter":"L","next_chapter":"S"}}"#)
                .unwrap();
        assert_eq!(config.hotkeys.mute, egui::Key::C);
        assert_eq!(config.hotkeys.add_chapter, egui::Key::L);
        assert_ne!(config.hotkeys.open_chapters, config.hotkeys.add_chapter);
        assert_ne!(
            config.hotkeys.set_current_seek_start,
            config.hotkeys.next_chapter
        );
        assert!(!config.hide_chapters_before_start);
        let reloaded = AppConfig::parse(&serde_json::to_string(&config).unwrap()).unwrap();
        assert_eq!(config.hotkeys.add_chapter, reloaded.hotkeys.add_chapter);
    }
}

#[cfg(test)]
#[test]
fn cursor_mode_defaults_and_round_trips() {
    let mut config = AppConfig::parse(r#"{"volume":25}"#).unwrap();
    assert_eq!(config.cursor_mode, CursorMode::System);
    assert_eq!(config.volume, 25);

    config.cursor_mode = CursorMode::Software;
    config.hide_chapters_before_start = true;
    let saved = serde_json::to_string(&config).unwrap();
    assert!(AppConfig::parse(&saved).unwrap().hide_chapters_before_start);
    assert_eq!(
        AppConfig::parse(&saved).unwrap().cursor_mode,
        CursorMode::Software
    );
}
