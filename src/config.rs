use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::theme::{TextCase, Theme, ThemeKind};

fn config_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("navely")
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub server_url: String,
    pub username: String,
    pub password: String,

    pub theme: ThemeKind,
    pub accent: [u8; 3],
    pub bg_tone: u8,
    pub radius: f32,
    pub font_scale: f32,
    pub cover_art: bool,
    pub borders: bool,
    pub compact: bool,
    pub text_case: TextCase,
    pub font_sans: String,
    pub font_mono: String,

    pub volume: f32,
    pub transcode: bool,
    pub bitrate: u32,
    pub demo: bool,
    pub cache_limit_mb: u32,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            server_url: String::new(),
            username: String::new(),
            password: String::new(),
            theme: ThemeKind::Tui,
            accent: [182, 108, 126],
            bg_tone: 0,
            radius: 12.0,
            font_scale: 1.0,
            cover_art: true,
            borders: true,
            compact: false,
            text_case: TextCase::Title,
            font_sans: String::new(),
            font_mono: String::new(),
            volume: 0.8,
            transcode: true,
            bitrate: 320,
            demo: false,
            cache_limit_mb: 256,
        }
    }
}

impl Config {
    pub fn theme_style(&self) -> Theme {
        Theme::build(
            self.theme,
            self.accent,
            self.bg_tone,
            self.radius,
            self.font_scale,
            self.borders,
            self.cover_art,
            self.compact,
            self.text_case,
        )
    }
}

pub fn load() -> Config {
    let path = config_dir().join("config.toml");
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| toml::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save(config: &Config) {
    let dir = config_dir();
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    if let Ok(text) = toml::to_string_pretty(config) {
        let _ = std::fs::write(dir.join("config.toml"), text);
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub ts: i64,
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub cover: String,
    pub genre: String,
    pub duration: u32,
}

pub fn load_history() -> Vec<HistoryEntry> {
    let path = config_dir().join("history.json");
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save_history(history: &[HistoryEntry]) {
    let dir = config_dir();
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    if let Ok(text) = serde_json::to_string(history) {
        let _ = std::fs::write(dir.join("history.json"), text);
    }
}

pub fn now_ts() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y } as i32, m, d)
}

pub fn ymd(ts: i64) -> (i32, u32, u32) {
    civil_from_days(ts.div_euclid(86_400))
}

pub fn year_of(ts: i64) -> i32 {
    ymd(ts).0
}

pub fn day_label(ts: i64) -> String {
    let (y, m, d) = ymd(ts);
    format!("{y:04}-{m:02}-{d:02}")
}
