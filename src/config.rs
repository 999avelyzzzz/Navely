use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::theme::{TextCase, Theme, ThemeKind};

fn config_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("navely")
}

/// One Navidrome server. The live fields in `Config` always hold the active one.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub name: String,
    pub url: String,
    pub username: String,
    pub password: String,
}

impl Default for Session {
    fn default() -> Self {
        Session {
            name: String::new(),
            url: String::new(),
            username: String::new(),
            password: String::new(),
        }
    }
}

/// The host part of a server address, for display.
pub fn host_of(url: &str) -> String {
    url.trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_end_matches('/')
        .to_string()
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub server_url: String,
    pub username: String,
    pub password: String,
    pub sessions: Vec<Session>,
    pub active_session: usize,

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
    pub stats_path: String,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            server_url: String::new(),
            username: String::new(),
            password: String::new(),
            sessions: Vec::new(),
            active_session: 0,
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
            stats_path: "~/Navely/stats.json".to_string(),
        }
    }
}

impl Config {
    /// At least one session exists, and it holds the live server fields.
    pub fn normalise_sessions(&mut self) {
        if self.sessions.is_empty() {
            self.sessions.push(Session::default());
            self.active_session = 0;
        }
        if self.active_session >= self.sessions.len() {
            self.active_session = 0;
        }
        let active = self.active_session;
        if !self.server_url.trim().is_empty() {
            self.sessions[active].url = self.server_url.clone();
            self.sessions[active].username = self.username.clone();
            self.sessions[active].password = self.password.clone();
        }
        if self.sessions[active].name.trim().is_empty() {
            let host = host_of(&self.sessions[active].url);
            self.sessions[active].name = if host.is_empty() {
                "session".to_string()
            } else {
                host
            };
        }
    }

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

/// Every setting lives in this file.
pub fn settings_file() -> PathBuf {
    expand_path("~/Navely/settings.json")
}

/// Older versions kept a toml file next to the config.
fn legacy_file() -> PathBuf {
    config_dir().join("config.toml")
}

pub fn load() -> Config {
    let path = settings_file();
    let text = std::fs::read_to_string(&path).ok();
    let mut config: Config = match text
        .as_deref()
        .and_then(|text| serde_json::from_str(text).ok())
    {
        Some(config) => config,
        None => std::fs::read_to_string(legacy_file())
            .ok()
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default(),
    };
    let migrated = text.is_none();
    config.normalise_sessions();
    // Write the json file once, so the old toml becomes the new file.
    if migrated {
        save(&config);
    }
    config
}

pub fn save(config: &Config) {
    let path = settings_file();
    if let Some(dir) = path.parent() {
        if std::fs::create_dir_all(dir).is_err() {
            return;
        }
    }
    if let Ok(text) = serde_json::to_string_pretty(config) {
        let _ = std::fs::write(path, text);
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

/// `~/` at the start of a path means the home folder.
pub fn expand_path(path: &str) -> PathBuf {
    let path = path.trim();
    if let Some(rest) = path.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    if path == "~" {
        if let Some(home) = dirs::home_dir() {
            return home;
        }
    }
    PathBuf::from(path)
}

/// File that holds the play history behind the year stats.
pub fn stats_file(config: &Config) -> PathBuf {
    if config.stats_path.trim().is_empty() {
        return config_dir().join("history.json");
    }
    expand_path(&config.stats_path)
}

pub fn load_history(path: &std::path::Path) -> Vec<HistoryEntry> {
    let read = |file: &std::path::Path| {
        std::fs::read_to_string(file)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
    };
    if let Some(list) = read(path) {
        return list;
    }
    // Older versions kept the file next to the config.
    let legacy = config_dir().join("history.json");
    if path != legacy {
        if let Some(list) = read(&legacy) {
            return list;
        }
    }
    Vec::new()
}

pub fn save_history(path: &std::path::Path, history: &[HistoryEntry]) {
    if let Some(dir) = path.parent() {
        if std::fs::create_dir_all(dir).is_err() {
            return;
        }
    }
    if let Ok(text) = serde_json::to_string(history) {
        let _ = std::fs::write(path, text);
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
