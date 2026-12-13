use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

use eframe::egui;
use egui::{Align2, Color32, Context, Rect, RichText, Rounding, Stroke, TextureHandle, Ui, Vec2};

use crate::audio::Audio;
use crate::config::{self, Config, HistoryEntry};
use crate::covers::CoverCache;
use crate::demo;
use crate::model::{Album, Artist, ArtistInfo, Playlist, SearchResults, Song, StarKind, Starred};
use crate::subsonic::{Client, Lyrics};
use crate::theme::{noctalia_path, Noctalia, TextCase, Theme, ThemeKind};
use crate::widgets::{self, Transport};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum View {
    Home,
    Year,
    Favorites,
    Playlists,
    Albums,
    Artists,
    Recents,
    Search,
    Settings,
    Playlist(String),
    Album(String),
    Artist(String),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AlbumsKind {
    Newest,
    Recent,
    Frequent,
    Alphabetical,
}

enum Msg {
    Ping(Result<String, String>),
    Albums(AlbumsKind, u32, Vec<Album>),
    Album(Box<(Album, Vec<Song>)>),
    Playlists(Vec<Playlist>),
    PlaylistSongs(String, Vec<Song>),
    Artists(Vec<Artist>),
    ArtistDetail(Box<(Artist, Vec<Album>, Vec<Song>)>),
    ArtistInfo(Box<ArtistInfo>),
    Starred(Box<Starred>),
    Songs(Vec<Song>),
    Search(u64, Box<SearchResults>),
    Lyrics(String, Option<Lyrics>),
    Fail(String),
}

type StyleKey = (ThemeKind, [u8; 3], u8, u32, u32, bool, bool, bool, TextCase);

pub struct App {
    pub cfg: Config,
    saved_cfg: Config,
    dirty_since: Option<Instant>,
    style_key: Option<StyleKey>,
    pub theme: Theme,
    noctalia: Option<Noctalia>,
    noctalia_mtime: Option<std::time::SystemTime>,
    noctalia_check: Instant,
    pub client: Option<Client>,
    client_key: (String, String, String),
    tx: Sender<Msg>,
    rx: Receiver<Msg>,

    pub covers: CoverCache,

    pub view: View,
    pub albums: HashMap<AlbumsKind, Vec<Album>>,
    pub album_offsets: HashMap<AlbumsKind, u32>,
    pub loading_albums: HashSet<AlbumsKind>,
    pub playlists: Option<Vec<Playlist>>,
    pub loading_playlists: bool,
    pub artists: Option<Vec<Artist>>,
    pub loading_artists: bool,
    pub album_detail: Option<(Album, Vec<Song>)>,
    pub loading_album: bool,
    pub playlist_detail: Option<(String, Vec<Song>)>,
    pub loading_playlist: bool,
    pub star: Option<Starred>,
    star_songs: HashSet<String>,
    star_albums: HashSet<String>,
    star_artists: HashSet<String>,
    pub loading_star: bool,
    pub artist_detail: Option<(Artist, Vec<Album>, Vec<Song>)>,
    pub artist_info: Option<ArtistInfo>,
    pub show_bio: bool,
    pub loading_artist: bool,
    pub random_songs: Vec<Song>,

    pub search: String,
    pub search_results: Option<SearchResults>,
    pub loading_search: bool,
    pub search_tab: usize,
    pub search_due: Option<Instant>,
    pub search_focus: bool,
    search_gen: u64,
    search_loaded: String,

    pub history: Vec<HistoryEntry>,

    pub queue: Vec<Song>,
    pub qidx: usize,
    pub now: Option<Song>,
    pub playing: bool,
    pub pos: f32,
    pub dur: f32,
    pub loading_track: bool,
    pub audio: Audio,
    demo_start: Option<Instant>,

    pub toast: Option<(String, Instant)>,
    pub status: String,
    pub show_queue: bool,
    pub year: i32,
    home_loaded: bool,
    pub album_sort: usize,

    pub fonts: Vec<crate::fonts::OsFont>,
    font_key: Option<(String, String)>,

    pub show_lyrics: bool,
    pub lyrics: Option<Lyrics>,
    pub lyrics_song: String,
    pub loading_lyrics: bool,
    lyrics_cache: HashMap<String, Option<Lyrics>>,
    lyrics_line: Option<usize>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> App {
        let cfg = config::load();
        let theme = cfg.theme_style();
        let (tx, rx) = channel();
        let client = App::make_client(&cfg);
        let history = config::load_history(&config::stats_file(&cfg));
        let cache_limit = cfg.cache_limit_mb;
        let mut app = App {
            saved_cfg: cfg.clone(),
            cfg,
            dirty_since: None,
            style_key: None,
            theme,
            noctalia: None,
            noctalia_mtime: None,
            noctalia_check: Instant::now(),
            client,
            client_key: (String::new(), String::new(), String::new()),
            tx,
            rx,
            covers: CoverCache::new(cache_limit),
            view: View::Home,
            albums: HashMap::new(),
            album_offsets: HashMap::new(),
            loading_albums: HashSet::new(),
            playlists: None,
            loading_playlists: false,
            artists: None,
            loading_artists: false,
            album_detail: None,
            loading_album: false,
            playlist_detail: None,
            loading_playlist: false,
            star: None,
            star_songs: HashSet::new(),
            star_albums: HashSet::new(),
            star_artists: HashSet::new(),
            loading_star: false,
            artist_detail: None,
            artist_info: None,
            show_bio: false,
            loading_artist: false,
            random_songs: Vec::new(),
            search: String::new(),
            search_results: None,
            loading_search: false,
            search_tab: 0,
            search_due: None,
            search_focus: false,
            search_gen: 0,
            search_loaded: String::new(),
            history,
            queue: Vec::new(),
            qidx: 0,
            now: None,
            playing: false,
            pos: 0.0,
            dur: 0.0,
            loading_track: false,
            audio: Audio::new(),
            demo_start: None,
            toast: None,
            status: String::new(),
            show_queue: false,
            fonts: crate::fonts::list(),
            font_key: None,
            show_lyrics: false,
            lyrics: None,
            lyrics_song: String::new(),
            loading_lyrics: false,
            lyrics_cache: HashMap::new(),
            lyrics_line: None,
            year: config::ymd(config::now_ts()).0,
            home_loaded: false,
            album_sort: 0,
        };
        app.client_key = (
            app.cfg.server_url.clone(),
            app.cfg.username.clone(),
            app.cfg.password.clone(),
        );
        app.covers.set_namespace(&app.cfg.server_url);
        app.audio.set_volume(app.cfg.volume);
        app.watch_noctalia(&cc.egui_ctx, true);
        app.apply_style(&cc.egui_ctx);
        app.open(View::Home);
        if app.is_demo() && app.cfg.server_url.trim().is_empty() {
            app.set_toast("demo library — add your Navidrome server in settings");
        }
        app
    }

    pub fn noctalia_loaded(&self) -> bool {
        self.noctalia.is_some()
    }

    pub fn noctalia_file(&self) -> String {
        noctalia_path().display().to_string()
    }

    pub fn client_from(cfg: &Config) -> Option<Client> {
        App::make_client(cfg)
    }

    fn make_client(cfg: &Config) -> Option<Client> {
        let url = cfg.server_url.trim();
        if url.is_empty() {
            None
        } else {
            Some(Client::new(url, &cfg.username, &cfg.password))
        }
    }

    pub fn is_demo(&self) -> bool {
        self.cfg.demo || self.client.is_none()
    }

    pub fn server_label(&self) -> String {
        if self.is_demo() {
            "demo library".to_string()
        } else {
            self.cfg
                .server_url
                .trim()
                .trim_start_matches("https://")
                .trim_start_matches("http://")
                .trim_end_matches('/')
                .to_string()
        }
    }

    pub fn set_toast(&mut self, message: impl Into<String>) {
        self.toast = Some((message.into(), Instant::now()));
    }

    fn style_key(&self) -> StyleKey {
        (
            self.cfg.theme,
            self.cfg.accent,
            self.cfg.bg_tone,
            self.cfg.radius.to_bits(),
            self.cfg.font_scale.to_bits(),
            self.cfg.borders,
            self.cfg.cover_art,
            self.cfg.compact,
            self.cfg.text_case,
        )
    }

    fn apply_style(&mut self, ctx: &Context) {
        let key = self.style_key();
        if self.style_key == Some(key) {
            return;
        }
        self.style_key = Some(key);
        self.theme = self.build_theme();
        ctx.set_style(self.theme.style());
    }

    /// Load the fonts picked in the settings from the system.
    fn apply_fonts(&mut self, ctx: &Context) {
        let key = (self.cfg.font_sans.clone(), self.cfg.font_mono.clone());
        if self.font_key.as_ref() == Some(&key) {
            return;
        }
        self.font_key = Some(key);
        let mut definitions = egui::FontDefinitions::default();
        if let Some(path) = crate::fonts::find(&self.cfg.font_sans) {
            if let Ok(bytes) = std::fs::read(&path) {
                definitions
                    .font_data
                    .insert("navely-sans".to_owned(), egui::FontData::from_owned(bytes));
                definitions
                    .families
                    .entry(egui::FontFamily::Proportional)
                    .or_default()
                    .insert(0, "navely-sans".to_owned());
            }
        }
        if let Some(path) = crate::fonts::find(&self.cfg.font_mono) {
            if let Ok(bytes) = std::fs::read(&path) {
                definitions
                    .font_data
                    .insert("navely-mono".to_owned(), egui::FontData::from_owned(bytes));
                definitions
                    .families
                    .entry(egui::FontFamily::Monospace)
                    .or_default()
                    .insert(0, "navely-mono".to_owned());
            }
        }
        ctx.set_fonts(definitions);
    }

    fn build_theme(&self) -> Theme {
        if self.cfg.theme == ThemeKind::Noctalia {
            if let Some(noctalia) = &self.noctalia {
                return Theme::from_noctalia(
                    noctalia,
                    self.cfg.radius,
                    self.cfg.font_scale,
                    self.cfg.borders,
                    self.cfg.cover_art,
                    self.cfg.compact,
                    self.cfg.text_case,
                );
            }
            let mut fallback = self.cfg.clone();
            fallback.theme = ThemeKind::Gui;
            return fallback.theme_style();
        }
        self.cfg.theme_style()
    }

    /// Read noctalia.css again and restyle when it changed.
    fn watch_noctalia(&mut self, ctx: &Context, force: bool) {
        if !force && self.noctalia_check.elapsed() < Duration::from_millis(700) {
            return;
        }
        self.noctalia_check = Instant::now();
        let path = noctalia_path();
        let mtime = std::fs::metadata(&path)
            .and_then(|meta| meta.modified())
            .ok();
        if !force && mtime == self.noctalia_mtime {
            return;
        }
        self.noctalia_mtime = mtime;
        self.noctalia = std::fs::read_to_string(&path)
            .ok()
            .and_then(|css| Noctalia::from_css(&css));
        if self.cfg.theme == ThemeKind::Noctalia {
            self.style_key = None;
            self.apply_style(ctx);
        }
    }

    // ---------------- data loading ----------------

    pub fn refresh(&mut self) {
        self.albums.clear();
        self.album_offsets.clear();
        self.playlists = None;
        self.artists = None;
        self.album_detail = None;
        self.playlist_detail = None;
        self.artist_detail = None;
        self.artist_info = None;
        self.show_bio = false;
        self.star = None;
        self.star_songs.clear();
        self.star_albums.clear();
        self.star_artists.clear();
        self.random_songs.clear();
        self.search_results = None;
        self.home_loaded = false;
        self.open(self.view.clone());
    }

    pub fn open(&mut self, view: View) {
        self.view = view.clone();
        match view {
            View::Home => self.load_home(),
            View::Albums => {
                if self.albums.get(&AlbumsKind::Alphabetical).is_none() {
                    self.load_albums(AlbumsKind::Alphabetical, false);
                }
            }
            View::Artists => {
                if self.artists.is_none() {
                    self.load_artists_data();
                }
            }
            View::Playlists => {
                if self.playlists.is_none() {
                    self.load_playlists_data();
                }
            }
            View::Recents => {
                if self.albums.get(&AlbumsKind::Recent).is_none() {
                    self.load_albums(AlbumsKind::Recent, false);
                }
            }
            View::Favorites => {
                if self.star.is_none() {
                    self.load_star();
                }
            }
            View::Year | View::Search | View::Settings => {}
            View::Album(id) => self.load_album(&id),
            View::Artist(id) => self.load_artist(&id),
            View::Playlist(id) => self.load_playlist(&id),
        }
    }

    fn load_home(&mut self) {
        self.home_loaded = true;
        if self.albums.get(&AlbumsKind::Newest).is_none() {
            self.load_albums(AlbumsKind::Newest, false);
        }
        if self.artists.is_none() {
            self.load_artists_data();
        }
        if self.playlists.is_none() {
            self.load_playlists_data();
        }
        if self.star.is_none() {
            self.load_star();
        }
        if self.random_songs.is_empty() {
            self.load_random_songs();
        }
    }

    pub fn load_random_songs_public(&mut self) {
        self.load_random_songs();
    }

    /// Copy the live server fields into the active session.
    pub fn save_sessions(&mut self) {
        let active = self.cfg.active_session;
        if let Some(session) = self.cfg.sessions.get_mut(active) {
            session.url = self.cfg.server_url.clone();
            session.username = self.cfg.username.clone();
            session.password = self.cfg.password.clone();
            if session.name.trim().is_empty() {
                let host = config::host_of(&session.url);
                session.name = if host.is_empty() {
                    "session".to_string()
                } else {
                    host
                };
            }
        }
    }

    /// Load the live fields from the active session and start clean.
    pub fn load_active_session(&mut self) {
        if let Some(session) = self.cfg.sessions.get(self.cfg.active_session) {
            self.cfg.server_url = session.url.clone();
            self.cfg.username = session.username.clone();
            self.cfg.password = session.password.clone();
        }
        self.client = App::make_client(&self.cfg);
        self.client_key = (
            self.cfg.server_url.clone(),
            self.cfg.username.clone(),
            self.cfg.password.clone(),
        );
        self.covers.set_namespace(&self.cfg.server_url);
        self.albums.clear();
        self.album_offsets.clear();
        self.loading_albums.clear();
        self.playlists = None;
        self.loading_playlists = false;
        self.artists = None;
        self.loading_artists = false;
        self.album_detail = None;
        self.artist_detail = None;
        self.artist_info = None;
        self.show_bio = false;
        self.star = None;
        self.star_songs.clear();
        self.star_albums.clear();
        self.star_artists.clear();
        self.playlist_detail = None;
        self.search_results = None;
        self.random_songs.clear();
        self.home_loaded = false;
        self.queue.clear();
        self.qidx = 0;
        self.now = None;
        self.playing = false;
        self.pos = 0.0;
        self.dur = 0.0;
        self.demo_start = None;
        self.lyrics = None;
        self.lyrics_cache.clear();
        self.audio.stop();
        // Stay in the settings while the user sets a session up.
        if matches!(self.view, View::Album(_) | View::Artist(_) | View::Playlist(_)) {
            self.view = View::Home;
        }
        self.load_home();
    }

    pub fn switch_session(&mut self, index: usize) {
        if index >= self.cfg.sessions.len() || index == self.cfg.active_session {
            return;
        }
        self.save_sessions();
        self.cfg.active_session = index;
        self.load_active_session();
        let name = self.cfg.sessions[index].name.clone();
        self.set_toast(format!("session: {name}"));
    }

    pub fn add_session(&mut self) {
        self.save_sessions();
        self.cfg.sessions.push(config::Session::default());
        self.cfg.active_session = self.cfg.sessions.len() - 1;
        self.load_active_session();
        self.set_toast("new session · type the address");
    }

    pub fn delete_session(&mut self) {
        if self.cfg.sessions.len() <= 1 {
            return;
        }
        let active = self.cfg.active_session.min(self.cfg.sessions.len() - 1);
        self.cfg.sessions.remove(active);
        if self.cfg.active_session >= self.cfg.sessions.len() {
            self.cfg.active_session = self.cfg.sessions.len() - 1;
        }
        self.load_active_session();
        self.save_sessions();
        self.set_toast("session deleted");
    }

    /// Where the year stats live, as text for the settings.
    pub fn stats_file_label(&self) -> String {
        config::stats_file(&self.cfg).display().to_string()
    }

    /// Read the stats file of the new path, or write the current plays there.
    pub fn reload_stats(&mut self) {
        let path = config::stats_file(&self.cfg);
        if path.exists() {
            self.history = config::load_history(&path);
        }
        config::save_history(&path, &self.history);
    }

    pub fn drop_cover_cache(&mut self) {
        self.covers.clear();
    }

    fn prefetch_covers(&mut self, ids: impl Iterator<Item = String>, px: u32) {
        let ids: Vec<String> = ids.filter(|id| !id.is_empty()).take(16).collect();
        let client = self.client.as_ref();
        self.covers.prefetch(client, &ids, px);
    }

    fn load_random_songs(&mut self) {
        if self.is_demo() {
            self.random_songs = demo::random_songs();
            return;
        }
        let Some(client) = self.client.clone() else { return };
        let tx = self.tx.clone();
        std::thread::spawn(move || match client.random_songs(30) {
            Ok(list) => {
                let _ = tx.send(Msg::Songs(list));
            }
            Err(err) => {
                let _ = tx.send(Msg::Fail(err));
            }
        });
    }

    pub fn load_albums(&mut self, kind: AlbumsKind, more: bool) {
        let offset = if more {
            self.album_offsets.get(&kind).copied().unwrap_or(0)
        } else {
            0
        };
        if !more {
            self.albums.insert(kind, Vec::new());
        }
        if self.is_demo() {
            self.albums.insert(kind, demo::albums(kind));
            self.album_offsets.insert(kind, 100);
            return;
        }
        let Some(client) = self.client.clone() else { return };
        let tx = self.tx.clone();
        self.loading_albums.insert(kind);
        let type_name = match kind {
            AlbumsKind::Newest => "newest",
            AlbumsKind::Recent => "recent",
            AlbumsKind::Frequent => "frequent",
            AlbumsKind::Alphabetical => "alphabeticalByName",
        };
        std::thread::spawn(move || match client.albums(type_name, 100, offset) {
            Ok(list) => {
                let _ = tx.send(Msg::Albums(kind, offset, list));
            }
            Err(err) => {
                let _ = tx.send(Msg::Fail(err));
            }
        });
    }

    fn load_playlists_data(&mut self) {
        if self.is_demo() {
            self.playlists = Some(demo::playlists());
            return;
        }
        let Some(client) = self.client.clone() else { return };
        let tx = self.tx.clone();
        self.loading_playlists = true;
        std::thread::spawn(move || match client.playlists() {
            Ok(list) => {
                let _ = tx.send(Msg::Playlists(list));
            }
            Err(err) => {
                let _ = tx.send(Msg::Fail(err));
            }
        });
    }

    fn load_artists_data(&mut self) {
        if self.is_demo() {
            self.artists = Some(demo::artists());
            return;
        }
        let Some(client) = self.client.clone() else { return };
        let tx = self.tx.clone();
        self.loading_artists = true;
        std::thread::spawn(move || match client.artists() {
            Ok(list) => {
                let _ = tx.send(Msg::Artists(list));
            }
            Err(err) => {
                let _ = tx.send(Msg::Fail(err));
            }
        });
    }

    pub fn load_album(&mut self, id: &str) {
        self.album_detail = None;
        self.loading_album = true;
        if self.is_demo() {
            self.album_detail = demo::album(id);
            self.loading_album = false;
            return;
        }
        let Some(client) = self.client.clone() else { return };
        let tx = self.tx.clone();
        let id = id.to_string();
        std::thread::spawn(move || match client.album(&id) {
            Ok(detail) => {
                let _ = tx.send(Msg::Album(Box::new(detail)));
            }
            Err(err) => {
                let _ = tx.send(Msg::Fail(err));
            }
        });
    }

    pub fn load_playlist(&mut self, id: &str) {
        self.playlist_detail = None;
        self.loading_playlist = true;
        if self.is_demo() {
            self.playlist_detail = demo::playlist(id);
            self.loading_playlist = false;
            return;
        }
        let Some(client) = self.client.clone() else { return };
        let tx = self.tx.clone();
        let id = id.to_string();
        std::thread::spawn(move || match client.playlist(&id) {
            Ok((name, songs)) => {
                let _ = tx.send(Msg::PlaylistSongs(name, songs));
            }
            Err(err) => {
                let _ = tx.send(Msg::Fail(err));
            }
        });
    }

    pub fn is_starred(&self, id: &str, kind: StarKind) -> bool {
        match kind {
            StarKind::Song => self.star_songs.contains(id),
            StarKind::Album => self.star_albums.contains(id),
            StarKind::Artist => self.star_artists.contains(id),
        }
    }

    /// Flip the star at once on screen, then tell the server.
    pub fn toggle_star(&mut self, id: &str, kind: StarKind) {
        if self.is_demo() {
            self.set_toast("stars need a server");
            return;
        }
        let want = !self.is_starred(id, kind);
        match kind {
            StarKind::Song => {
                if want {
                    self.star_songs.insert(id.to_string());
                } else {
                    self.star_songs.remove(id);
                }
            }
            StarKind::Album => {
                if want {
                    self.star_albums.insert(id.to_string());
                } else {
                    self.star_albums.remove(id);
                }
            }
            StarKind::Artist => {
                if want {
                    self.star_artists.insert(id.to_string());
                } else {
                    self.star_artists.remove(id);
                }
            }
        }
        if !want {
            if let Some(list) = &mut self.star {
                match kind {
                    StarKind::Song => list.songs.retain(|s| s.id != id),
                    StarKind::Album => list.albums.retain(|a| a.id != id),
                    StarKind::Artist => list.artists.retain(|a| a.id != id),
                }
            }
        }
        self.set_toast(if want { "starred" } else { "removed the star" });
        let Some(client) = self.client.clone() else { return };
        let tx = self.tx.clone();
        let id = id.to_string();
        std::thread::spawn(move || {
            if client.star(&id, want).is_err() {
                return;
            }
            if let Ok((songs, albums, artists)) = client.starred() {
                let _ = tx.send(Msg::Starred(Box::new(Starred {
                    songs,
                    albums,
                    artists,
                })));
            }
        });
    }

    pub fn load_star(&mut self) {
        self.loading_star = true;
        if self.is_demo() {
            self.star = Some(Starred::default());
            self.loading_star = false;
            return;
        }
        let Some(client) = self.client.clone() else { return };
        let tx = self.tx.clone();
        std::thread::spawn(move || match client.starred() {
            Ok((songs, albums, artists)) => {
                let _ = tx.send(Msg::Starred(Box::new(Starred {
                    songs,
                    albums,
                    artists,
                })));
            }
            Err(err) => {
                let _ = tx.send(Msg::Fail(err));
            }
        });
    }

    pub fn load_artist(&mut self, id: &str) {
        self.artist_detail = None;
        self.artist_info = None;
        self.show_bio = false;
        self.loading_artist = true;
        if self.is_demo() {
            self.artist_detail = demo::artist(id);
            self.loading_artist = false;
            return;
        }
        let Some(client) = self.client.clone() else { return };
        let tx = self.tx.clone();
        let id = id.to_string();
        let info_client = client.clone();
        let info_tx = self.tx.clone();
        let info_id = id.to_string();
        std::thread::spawn(move || match info_client.artist_info(&info_id) {
            Ok(info) => {
                let _ = info_tx.send(Msg::ArtistInfo(Box::new(info)));
            }
            Err(_) => {}
        });
        std::thread::spawn(move || match client.artist(&id) {
            Ok(detail) => {
                let _ = tx.send(Msg::ArtistDetail(Box::new(detail)));
            }
            Err(err) => {
                let _ = tx.send(Msg::Fail(err));
            }
        });
    }

    /// Ask for results after a short pause, so typing does not flood the server.
    pub fn schedule_search(&mut self) {
        self.search_due = Some(Instant::now());
    }

    pub fn run_search(&mut self) {
        self.search_due = None;
        let query = self.search.trim().to_string();
        if query.is_empty() {
            self.search_results = None;
            self.search_loaded.clear();
            self.loading_search = false;
            return;
        }
        if self.is_demo() {
            self.search_results = Some(demo::search(&query));
            self.search_loaded = query;
            self.loading_search = false;
            return;
        }
        if self.search_loaded == query && self.search_results.is_some() {
            return;
        }
        let Some(client) = self.client.clone() else { return };
        let tx = self.tx.clone();
        self.search_gen += 1;
        let generation = self.search_gen;
        self.loading_search = true;
        std::thread::spawn(move || match client.search(&query) {
            Ok(results) => {
                let _ = tx.send(Msg::Search(generation, Box::new(results)));
            }
            Err(err) => {
                let _ = tx.send(Msg::Fail(err));
            }
        });
    }

    pub fn test_connection(&mut self) {
        let Some(client) = self.client.clone() else {
            self.set_toast("no server address set");
            return;
        };
        self.status = "connecting…".to_string();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Ping(client.ping()));
        });
    }

    /// Cover texture for a Navidrome cover id. `px` is the requested pixel size
    /// and also part of the cache key.
    pub fn cover(&mut self, _ctx: &Context, id: &str, px: u32) -> Option<TextureHandle> {
        if !self.theme.cover_art {
            return None;
        }
        let client = self.client.as_ref();
        self.covers.get(client, id, px)
    }

    pub fn toggle_lyrics(&mut self) {
        self.show_lyrics = !self.show_lyrics;
        if self.show_lyrics {
            self.load_lyrics();
        }
    }

    pub fn load_lyrics(&mut self) {
        let Some(song) = self.now.clone() else { return };
        if self.lyrics_song == song.id && (self.lyrics.is_some() || self.loading_lyrics) {
            return;
        }
        self.lyrics_song = song.id.clone();
        self.lyrics_line = None;
        if let Some(cached) = self.lyrics_cache.get(&song.id) {
            self.lyrics = cached.clone();
            self.loading_lyrics = false;
            return;
        }
        self.lyrics = None;
        self.loading_lyrics = false;
        if self.is_demo() {
            return;
        }
        let Some(client) = self.client.clone() else { return };
        self.loading_lyrics = true;
        let tx = self.tx.clone();
        let id = song.id.clone();
        let artist = song.artist.clone();
        let title = song.title.clone();
        let duration = song.duration;
        std::thread::spawn(move || {
            let found = crate::lyrics_web::resolve(Some(&client), &id, &artist, &title, duration);
            let _ = tx.send(Msg::Lyrics(id, found.map(|(_, lyrics)| lyrics)));
        });
    }

    fn drain(&mut self, _ctx: &Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Ping(result) => match result {
                    Ok(status) => {
                        self.status = status;
                        self.set_toast("server reachable");
                    }
                    Err(err) => {
                        self.status = format!("error: {err}");
                        self.set_toast(format!("server error: {err}"));
                    }
                },
                Msg::Albums(kind, offset, list) => {
                    self.prefetch_covers(list.iter().map(|a| a.cover_id.clone()), 320);
                    self.loading_albums.remove(&kind);
                    if offset == 0 {
                        self.albums.insert(kind, list.clone());
                        self.album_offsets.insert(kind, list.len() as u32);
                    } else {
                        self.albums.entry(kind).or_default().extend(list.clone());
                        self.album_offsets.insert(kind, offset + list.len() as u32);
                    }
                }
                Msg::Album(detail) => {
                    self.prefetch_covers(std::iter::once(detail.0.cover_id.clone()), 640);
                    self.prefetch_covers(detail.1.iter().map(|s| s.cover_id.clone()), 96);
                    self.loading_album = false;
                    self.album_detail = Some(*detail);
                }
                Msg::Playlists(list) => {
                    self.prefetch_covers(list.iter().map(|p| p.cover_id.clone()), 320);
                    self.loading_playlists = false;
                    self.playlists = Some(list);
                }
                Msg::PlaylistSongs(name, songs) => {
                    self.prefetch_covers(songs.iter().map(|s| s.cover_id.clone()), 96);
                    self.loading_playlist = false;
                    self.playlist_detail = Some((name, songs));
                }
                Msg::Artists(list) => {
                    self.prefetch_covers(list.iter().map(|a| a.cover_id.clone()), 320);
                    self.loading_artists = false;
                    self.artists = Some(list);
                }
                Msg::Starred(list) => {
                    self.star_songs = list.songs.iter().map(|s| s.id.clone()).collect();
                    self.star_albums = list.albums.iter().map(|a| a.id.clone()).collect();
                    self.star_artists = list.artists.iter().map(|a| a.id.clone()).collect();
                    self.prefetch_covers(list.songs.iter().map(|s| s.cover_id.clone()), 96);
                    self.prefetch_covers(list.albums.iter().map(|a| a.cover_id.clone()), 320);
                    self.loading_star = false;
                    self.star = Some(*list);
                }
                Msg::ArtistInfo(info) => {
                    self.prefetch_covers(info.similar.iter().map(|a| a.cover_id.clone()), 320);
                    self.artist_info = Some(*info);
                }
                Msg::ArtistDetail(detail) => {
                    self.prefetch_covers(std::iter::once(detail.0.cover_id.clone()), 640);
                    self.prefetch_covers(detail.1.iter().map(|a| a.cover_id.clone()), 320);
                    self.prefetch_covers(detail.2.iter().map(|s| s.cover_id.clone()), 96);
                    self.loading_artist = false;
                    self.artist_detail = Some(*detail);
                }
                Msg::Songs(list) => {
                    self.prefetch_covers(list.iter().map(|s| s.cover_id.clone()), 320);
                    self.random_songs = list;
                }
                Msg::Search(generation, results) => {
                    if generation != self.search_gen {
                        continue;
                    }
                    self.prefetch_covers(results.songs.iter().map(|s| s.cover_id.clone()), 96);
                    self.prefetch_covers(results.albums.iter().map(|a| a.cover_id.clone()), 320);
                    self.prefetch_covers(results.artists.iter().map(|a| a.cover_id.clone()), 320);
                    self.loading_search = false;
                    self.search_loaded = self.search.trim().to_string();
                    self.search_results = Some(*results);
                }
                Msg::Lyrics(id, lyrics) => {
                    self.lyrics_cache.insert(id.clone(), lyrics.clone());
                    if self.now.as_ref().map(|s| s.id.as_str()) == Some(id.as_str()) {
                        self.lyrics = lyrics;
                        self.loading_lyrics = false;
                        self.lyrics_line = None;
                    }
                }

                Msg::Fail(message) => {
                    // Requests carry the auth token in the query. Keep it off screen.
                    let short = match message.find('?') {
                        Some(index) => format!("{} (server did not answer)", &message[..index]),
                        None => message,
                    };
                    let short: String = short.chars().take(160).collect();
                    self.loading_albums.clear();
                    self.loading_playlists = false;
                    self.loading_artists = false;
                    self.loading_album = false;
                    self.loading_playlist = false;
                    self.loading_artist = false;
                    self.loading_search = false;
                    self.set_toast(short);
                }
            }
        }
    }

    // ---------------- playback ----------------

    pub fn play_queue(&mut self, songs: Vec<Song>, index: usize) {
        if songs.is_empty() {
            return;
        }
        self.queue = songs;
        self.qidx = index.min(self.queue.len() - 1);
        self.play_current();
    }

    pub fn play_current(&mut self) {
        let Some(song) = self.queue.get(self.qidx).cloned() else {
            return;
        };
        self.now = Some(song.clone());
        self.dur = song.duration as f32;
        self.pos = 0.0;
        self.playing = true;
        self.demo_start = None;
        self.record(&song);
        self.lyrics = None;
        self.lyrics_song.clear();
        self.lyrics_line = None;
        if self.show_lyrics {
            self.load_lyrics();
        }

        if self.is_demo() {
            self.loading_track = false;
            self.demo_start = Some(Instant::now());
            return;
        }

        let Some(client) = self.client.clone() else { return };
        let url = client.stream_url(&song.id, self.cfg.transcode, self.cfg.bitrate);
        self.loading_track = false;
        match self.audio.play_url(&url) {
            Ok(()) => self.audio.set_volume(self.cfg.volume),
            Err(err) => {
                self.playing = false;
                self.set_toast(err);
            }
        }
    }

    fn record(&mut self, song: &Song) {
        self.history.insert(
            0,
            HistoryEntry {
                ts: config::now_ts(),
                id: song.id.clone(),
                title: song.title.clone(),
                artist: song.artist.clone(),
                album: song.album.clone(),
                cover: song.cover_id.clone(),
                genre: song.genre.clone(),
                duration: song.duration,
            },
        );
        self.history.truncate(900);
        config::save_history(&config::stats_file(&self.cfg), &self.history);
    }

    pub fn toggle(&mut self) {
        if self.now.is_none() {
            if !self.queue.is_empty() {
                self.play_current();
            } else if !self.random_songs.is_empty() {
                let list = self.random_songs.clone();
                self.play_queue(list, 0);
            }
            return;
        }
        self.playing = !self.playing;
        if self.is_demo() {
            if self.playing {
                self.demo_start = Some(Instant::now() - Duration::from_secs_f32(self.pos));
            } else {
                self.demo_start = None;
            }
        } else if self.playing {
            self.audio.resume();
        } else {
            self.audio.pause();
        }
    }

    pub fn next(&mut self) {
        if self.queue.is_empty() {
            return;
        }
        self.qidx = (self.qidx + 1) % self.queue.len();
        self.play_current();
    }

    pub fn prev(&mut self) {
        if self.queue.is_empty() {
            return;
        }
        self.qidx = if self.qidx == 0 {
            self.queue.len() - 1
        } else {
            self.qidx - 1
        };
        self.play_current();
    }

    pub fn seek_fraction(&mut self, fraction: f32) {
        let target = (fraction.clamp(0.0, 1.0) * self.dur).max(0.0);
        self.pos = target;
        if self.is_demo() {
            if self.playing {
                self.demo_start = Some(Instant::now() - Duration::from_secs_f32(self.pos));
            }
        } else {
            self.audio.seek(self.pos);
        }
    }

    pub fn progress(&self) -> f32 {
        if self.dur <= 0.0 {
            0.0
        } else {
            (self.pos / self.dur).clamp(0.0, 1.0)
        }
    }

    fn tick(&mut self) {
        self.audio.poll();
        self.audio.tick();
        if self.playing && !self.loading_track {
            if self.is_demo() {
                if let Some(start) = self.demo_start {
                    self.pos = start.elapsed().as_secs_f32();
                }
                if self.dur > 0.0 && self.pos >= self.dur {
                    self.next();
                }
            } else if !self.queue.is_empty() {
                if let Some(position) = self.audio.position() {
                    self.pos = position;
                }
                if let Some(duration) = self.audio.duration() {
                    if duration > 0.5 {
                        self.dur = duration.max(self.dur.min(duration));
                    }
                }
                if self.audio.ended() {
                    self.next();
                }
            }
        }
        if !self.is_demo() && (self.audio.volume() - self.cfg.volume).abs() > 0.002 {
            self.audio.set_volume(self.cfg.volume);
        }
        if let Some(due) = self.search_due {
            if due.elapsed() > Duration::from_millis(300) {
                self.run_search();
            }
        }
    }

    fn watch_config(&mut self) {
        if self.cfg != self.saved_cfg {
            if self.dirty_since.is_none() {
                self.dirty_since = Some(Instant::now());
            }
        } else {
            self.dirty_since = None;
        }
        if let Some(since) = self.dirty_since {
            if since.elapsed() > Duration::from_millis(500) {
                self.save_sessions();
                config::save(&self.cfg);
                self.saved_cfg = self.cfg.clone();
                self.dirty_since = None;
                let key = (
                    self.cfg.server_url.clone(),
                    self.cfg.username.clone(),
                    self.cfg.password.clone(),
                );
                if key != self.client_key {
                    self.client_key = key;
                    self.client = App::make_client(&self.cfg);
                    self.refresh();
                }
            }
        }
    }

    // ---------------- chrome ----------------

    fn top_bar(&mut self, ctx: &Context) {
        let theme = self.theme.clone();
        let mut frame = egui::Frame::none()
            .fill(theme.panel)
            .inner_margin(egui::Margin::symmetric(18.0, 0.0));
        if theme.kind == ThemeKind::Tui || theme.borders {
            frame = frame.stroke(Stroke::new(1.0_f32, theme.border));
        }
        egui::TopBottomPanel::top("top_bar")
            .exact_height(52.0)
            .frame(frame)
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(RichText::new(theme.name("navely")).font(theme.f(17.0)).color(theme.accent));
                    ui.label(RichText::new("//").font(theme.f(11.0)).color(theme.dim));
                    let mut crumb = self.crumb();
                    if crumb.chars().count() > 34 {
                        crumb = crumb.chars().take(33).collect::<String>() + "…";
                    }
                    ui.label(RichText::new(crumb).font(theme.f(11.0)).color(theme.dim));

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let room = ui.available_width();
                        if room > 300.0 && widgets::ghost_button(ui, &theme, "refresh").clicked() {
                            self.refresh();
                        }
                        let mut query = self.search.clone();
                        let search_width = (room - 180.0).clamp(110.0, 220.0);
                        let response = ui.add_sized(
                            [search_width, 26.0],
                            egui::TextEdit::singleline(&mut query)
                                .hint_text(theme.name("search"))
                                .font(theme.f(12.0))
                                .text_color(theme.text),
                        );
                        if response.changed() {
                            self.search = query;
                            self.schedule_search();
                        }
                        if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            self.open(View::Search);
                            self.run_search();
                        }
                        ui.label(
                            RichText::new(theme.name(if self.is_demo() { "demo" } else { "server" }))
                                .font(theme.f(10.0))
                                .color(if self.is_demo() { theme.dim } else { theme.accent }),
                        );
                    });
                });
            });
    }

    fn crumb(&self) -> String {
        match &self.view {
            View::Home => "~/home".to_string(),
            View::Year => "~/your-year".to_string(),
            View::Favorites => "~/favorites".to_string(),
            View::Playlists => "~/playlists".to_string(),
            View::Albums => "~/albums".to_string(),
            View::Artists => "~/artists".to_string(),
            View::Recents => "~/recents".to_string(),
            View::Search => "~/search".to_string(),
            View::Settings => "~/settings".to_string(),
            View::Album(_) => "~/albums/album".to_string(),
            View::Artist(_) => "~/artists/artist".to_string(),
            View::Playlist(_) => "~/playlists/playlist".to_string(),
        }
    }

    fn sidebar(&mut self, ctx: &Context) {
        let theme = self.theme.clone();
        let width = if theme.compact { 168.0 } else { 202.0 };
        let mut frame = egui::Frame::none()
            .fill(theme.bg)
            .inner_margin(egui::Margin::symmetric(12.0, 14.0));
        if theme.kind == ThemeKind::Tui || theme.borders {
            frame = frame.stroke(Stroke::new(1.0_f32, theme.border));
        }
        egui::SidePanel::left("sidebar")
            .exact_width(width)
            .resizable(false)
            .frame(frame)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = if theme.compact { 3.0 } else { 5.0 };
                if theme.is_tui() {
                    widgets::terminal_rule_label(ui, &theme, "library", false);
                } else {
                    ui.label(
                        RichText::new(theme.name("library").to_uppercase())
                            .font(theme.f(9.5))
                            .color(theme.dim),
                    );
                }
                ui.add_space(8.0);
                let items: [(&str, View); 5] = [
                    ("home", View::Home),
                    ("your year", View::Year),
                    ("favorites", View::Favorites),
                    ("recents", View::Recents),
                    ("search", View::Search),
                ];
                for (label, view) in items {
                    if self.nav_item(ui, label, self.view == view).clicked() {
                        self.open(view);
                    }
                }
                ui.add_space(10.0);
                if theme.is_tui() {
                    widgets::terminal_rule_label(ui, &theme, "collection", false);
                } else {
                    ui.label(
                        RichText::new(theme.name("collection").to_uppercase())
                            .font(theme.f(9.5))
                            .color(theme.dim),
                    );
                }
                ui.add_space(8.0);
                let items: [(&str, View); 3] = [
                    ("playlists", View::Playlists),
                    ("albums", View::Albums),
                    ("artists", View::Artists),
                ];
                for (label, view) in items {
                    if self.nav_item(ui, label, self.view == view).clicked() {
                        self.open(view);
                    }
                }
                ui.add_space(10.0);
                if self.nav_item(ui, "settings", self.view == View::Settings).clicked() {
                    self.open(View::Settings);
                }

                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("{} · v{}", self.server_label(), env!("CARGO_PKG_VERSION")))
                            .font(theme.f(9.5))
                            .color(theme.dim),
                    );
                    if !self.cfg.demo && self.client.is_some() {
                        ui.label(
                            RichText::new("subsonic api 1.16.1")
                                .font(theme.f(9.5))
                                .color(theme.dim),
                        );
                    }
                });
            });
    }

    fn nav_item(&mut self, ui: &mut Ui, label: &str, active: bool) -> egui::Response {
        let theme = self.theme.clone();
        let height = if theme.compact { 26.0 } else { 30.0 };
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), height), egui::Sense::click());
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        let painter = ui.painter();
        let background = if active {
            theme.accent
        } else if response.hovered() {
            theme.hover
        } else {
            Color32::TRANSPARENT
        };
        let fill_rect = if theme.is_tui() {
            Rect::from_min_max(
                rect.min,
                egui::pos2((rect.max.x - 10.0).max(rect.min.x), rect.max.y),
            )
        } else {
            rect
        };
        painter.rect_filled(fill_rect, theme.rounding(), background);
        let color = if active {
            theme.accent_text
        } else if response.hovered() {
            theme.text
        } else {
            theme.dim
        };
        let label = theme.name(label);
        let text = if theme.kind == ThemeKind::Tui {
            format!("{} {}", if active { ">" } else { " " }, label)
        } else {
            format!("  {label}")
        };
        painter.text(
            rect.left_center() + Vec2::new(8.0, 0.0),
            Align2::LEFT_CENTER,
            text,
            theme.f(if theme.kind == ThemeKind::Tui { 12.5 } else { 13.5 }),
            color,
        );
        response
    }

    fn player_bar(&mut self, ctx: &Context) {
        let theme = self.theme.clone();
        let height = if theme.compact { 66.0 } else { 80.0 };
        let mut frame = egui::Frame::none()
            .fill(theme.panel)
            .inner_margin(egui::Margin::symmetric(16.0, 8.0));
        if theme.kind == ThemeKind::Tui || theme.borders {
            frame = frame.stroke(Stroke::new(1.0_f32, theme.border));
        }
        egui::TopBottomPanel::bottom("player")
            .exact_height(height)
            .frame(frame)
            .show(ctx, |ui| {
                let total = ui.available_width();
                let narrow = total < 780.0;
                let left_width = if narrow { 150.0 } else { 230.0 };
                let right_width = if narrow { 96.0 } else { 210.0 };
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(left_width, height - 20.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_min_width(left_width);
                            ui.set_max_width(left_width);
                            self.now_playing_info(ui);
                        },
                    );

                    let center_width = (total - left_width - right_width - 24.0).max(140.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(center_width, height - 20.0),
                        egui::Layout::top_down(egui::Align::Center),
                        |ui| {
                            ui.add_space(2.0);
                            ui.horizontal(|ui| {
                                if self.transport_button(ui, Transport::Prev).clicked() {
                                    self.prev();
                                }
                                let kind = if self.playing { Transport::Pause } else { Transport::Play };
                                if self.transport_button(ui, kind).clicked() {
                                    self.toggle();
                                }
                                if self.transport_button(ui, Transport::Next).clicked() {
                                    self.next();
                                }
                            });
                            ui.horizontal(|ui| {
                                let time_font = theme.f(10.5);
                                ui.label(RichText::new(dur_fmt(self.pos)).font(time_font.clone()).color(theme.dim));
                                let bar_width = (ui.available_width() - 60.0).max(80.0);
                                if let Some(fraction) = widgets::progress_bar(ui, &theme, self.progress(), bar_width, true) {
                                    self.seek_fraction(fraction);
                                }
                                ui.label(
                                    RichText::new(dur_fmt(self.dur))
                                        .font(time_font)
                                        .color(theme.dim),
                                );
                            });
                        },
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::ghost_button(ui, &theme, "queue").clicked() {
                            self.show_queue = true;
                        }
                        if widgets::ghost_button(ui, &theme, "lyrics").clicked() {
                            self.toggle_lyrics();
                        }
                        if !narrow {
                            if let Some(fraction) = widgets::progress_bar(ui, &theme, self.cfg.volume / 1.2, 80.0, true) {
                                self.cfg.volume = (fraction * 1.2).clamp(0.0, 1.2);
                                self.audio.set_volume(self.cfg.volume);
                            }
                            ui.label(RichText::new("vol").font(theme.f(10.5)).color(theme.dim));
                        }
                    });
                });
            });
    }

    fn now_playing_info(&mut self, ui: &mut Ui) {
        let theme = self.theme.clone();
        let ctx = ui.ctx().clone();
        match self.now.clone() {
            Some(song) => {
                let texture = self.cover(&ctx, &song.cover_id, 96);
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(46.0), egui::Sense::hover());
                widgets::cover_image(ui.painter(), rect, &theme, texture.as_ref(), &song.id, &song.title);
                ui.add_space(10.0);
                let room = ui.available_width();
                let chars = (room / (theme.f(13.0).size * 0.58)).max(5.0) as usize;
                let mut title = song.title.clone();
                if title.chars().count() > chars {
                    title = title.chars().take(chars.saturating_sub(1)).collect::<String>() + "…";
                }
                ui.vertical(|ui| {
                    ui.label(RichText::new(title).font(theme.f(13.0)).color(theme.text));
                    if room > 150.0 {
                        let sub = if self.loading_track {
                            "loading…".to_string()
                        } else {
                            format!("{} · {}", song.artist, song.album)
                        };
                        ui.label(RichText::new(sub).font(theme.f(10.5)).color(theme.dim));
                    }
                });
            }
            None => {
                let room = ui.available_width();
                ui.vertical(|ui| {
                    ui.label(RichText::new(theme.name("nothing playing")).font(theme.f(13.0)).color(theme.dim));
                    if room > 210.0 {
                        ui.label(
                            RichText::new(theme.name("pick an album, a playlist or a song"))
                                .font(theme.f(10.5))
                                .color(theme.dim),
                        );
                    }
                });
            }
        }
    }

    fn queue_window(&mut self, ctx: &Context) {
        if !self.show_queue {
            return;
        }
        let theme = self.theme.clone();
        let mut open = self.show_queue;
        egui::Window::new("queue")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(420.0)
            .frame(
                egui::Frame::none()
                    .fill(theme.panel)
                    .stroke(Stroke::new(1.0_f32, theme.border))
                    .rounding(theme.rounding())
                    .inner_margin(egui::Margin::same(12.0)),
            )
            .show(ctx, |ui| {
                if self.queue.is_empty() {
                    ui.label(RichText::new(theme.name("queue is empty")).color(theme.dim).font(theme.f(12.0)));
                    return;
                }
                egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    let cover_ctx = ui.ctx().clone();
                    for index in 0..self.queue.len() {
                        let song = self.queue[index].clone();
                        let active = index == self.qidx;
                        let (rect, response) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 32.0),
                            egui::Sense::click(),
                        );
                        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                        if !rect.intersects(ui.clip_rect()) {
                            continue;
                        }
                        let texture = self.cover(&cover_ctx, &song.cover_id, 96);
                        let painter = ui.painter();
                        if active {
                            painter.rect_filled(rect, theme.rounding(), theme.hover);
                        }
                        let art = Rect::from_center_size(
                            rect.left_center() + Vec2::new(16.0, 0.0),
                            Vec2::splat(24.0),
                        );
                        widgets::cover_image(painter, art, &theme, texture.as_ref(), &song.id, &song.title);
                        painter.text(
                            rect.left_center() + Vec2::new(36.0, 0.0),
                            Align2::LEFT_CENTER,
                            format!("{:02}  {} — {}", index + 1, song.title, song.artist),
                            theme.f(12.0),
                            if active { theme.accent } else { theme.text },
                        );
                        painter.text(
                            rect.right_center() - Vec2::new(8.0, 0.0),
                            Align2::RIGHT_CENTER,
                            dur_fmt(song.duration as f32),
                            theme.f(10.5),
                            theme.dim,
                        );
                        if response.clicked() {
                            self.qidx = index;
                            self.play_current();
                        }
                    }
                });
            });
        self.show_queue = open;
    }

    fn status_line(&mut self, ctx: &Context) {
        if !self.theme.is_tui() {
            return;
        }
        let theme = self.theme.clone();
        egui::TopBottomPanel::bottom("status_line")
            .exact_height(22.0)
            .frame(
                egui::Frame::none()
                    .fill(theme.panel)
                    .inner_margin(egui::Margin::symmetric(14.0, 0.0)),
            )
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                ui.painter().line_segment(
                    [rect.left_top(), rect.right_top()],
                    Stroke::new(1.0_f32, theme.border),
                );
                ui.horizontal_centered(|ui| {
                    ui.label(RichText::new(">").font(theme.f(10.0)).color(theme.accent));
                    ui.label(
                        RichText::new(format!(" {}", self.crumb()))
                            .font(theme.f(10.0))
                            .color(theme.dim),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!(
                                "{} queued · {} plays ",
                                self.queue.len(),
                                self.history.len()
                            ))
                            .font(theme.f(10.0))
                            .color(theme.dim),
                        );
                    });
                });
            });
    }

    fn lyrics_window(&mut self, ctx: &Context) {
        if !self.show_lyrics {
            return;
        }
        let theme = self.theme.clone();
        let mut open = self.show_lyrics;
        egui::Window::new(theme.name("lyrics"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size(Vec2::new(470.0, 430.0))
            .min_width(320.0)
            .min_height(220.0)
            .frame(
                egui::Frame::none()
                    .fill(theme.panel)
                    .stroke(Stroke::new(1.0_f32, theme.border))
                    .rounding(theme.rounding())
                    .inner_margin(egui::Margin::symmetric(16.0, 14.0)),
            )
            .show(ctx, |ui| {
                let Some(song) = self.now.clone() else {
                    ui.label(
                        RichText::new(theme.name("nothing playing"))
                            .font(theme.f(12.0))
                            .color(theme.dim),
                    );
                    return;
                };
                ui.label(
                    RichText::new(format!("{} — {}", song.title, song.artist))
                        .font(theme.f(12.5))
                        .color(theme.text),
                );
                ui.add_space(10.0);
                if self.loading_lyrics {
                    ui.label(
                        RichText::new(theme.name("loading…"))
                            .font(theme.f(12.0))
                            .color(theme.dim),
                    );
                    return;
                }
                let Some(lyrics) = self.lyrics.clone() else {
                    ui.label(
                        RichText::new(theme.name("no lyrics for this track"))
                            .font(theme.f(12.0))
                            .color(theme.dim),
                    );
                    return;
                };
                if lyrics.is_empty() {
                    ui.label(
                        RichText::new(theme.name("no lyrics for this track"))
                            .font(theme.f(12.0))
                            .color(theme.dim),
                    );
                    return;
                }
                let active = if lyrics.synced {
                    lyrics.index_at((self.pos * 1000.0) as u64)
                } else {
                    None
                };
                let should_scroll = active.is_some() && active != self.lyrics_line;
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (index, line) in lyrics.lines.iter().enumerate() {
                            let is_active = active == Some(index);
                            let color = if is_active {
                                theme.accent
                            } else if lyrics.synced {
                                theme.dim
                            } else {
                                theme.text
                            };
                            let size = if is_active { 15.0 } else { 12.5 };
                            let text = if line.text.trim().is_empty() {
                                " ".to_string()
                            } else {
                                line.text.clone()
                            };
                            let response = ui.label(
                                RichText::new(text)
                                    .font(theme.f(size))
                                    .color(color),
                            );
                            if is_active && should_scroll {
                                response.scroll_to_me(Some(egui::Align::Center));
                            }
                        }
                    });
                self.lyrics_line = active;
            });
        self.show_lyrics = open;
    }

    fn toast(&mut self, ctx: &Context) {
        let Some((message, at)) = self.toast.clone() else {
            return;
        };
        if at.elapsed() > Duration::from_secs(5) {
            self.toast = None;
            return;
        }
        let theme = self.theme.clone();
        egui::Area::new(egui::Id::new("navely_toast"))
            .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-20.0, -100.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(theme.panel_alt)
                    .stroke(Stroke::new(1.0_f32, theme.border))
                    .rounding(Rounding::same(theme.radius))
                    .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                    .show(ui, |ui| {
                        ui.set_max_width(420.0);
                        ui.label(RichText::new(theme.name(&message)).font(theme.f(11.5)).color(theme.text));
                    });
            });
    }

    fn handle_keys(&mut self, ctx: &Context) {
        let find = ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F));
        if find {
            self.open(View::Search);
            self.search_focus = true;
            return;
        }
        if ctx.memory(|m| m.focused().is_some()) {
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Space)) {
            self.toggle();
        }
    }

    fn central(&mut self, ctx: &Context) {
        let theme = self.theme.clone();
        let margin: f32 = if theme.is_tui() {
            if theme.compact { 14.0 } else { 20.0 }
        } else if theme.compact {
            16.0
        } else {
            28.0
        };
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(theme.bg)
                    .inner_margin(egui::Margin::symmetric(margin, 14.0)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.view_current(ui);
                        ui.add_space(24.0);
                    });
            });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        let started = std::time::Instant::now();
        self.watch_noctalia(ctx, false);
        self.apply_style(ctx);
        self.apply_fonts(ctx);
        self.drain(ctx);
        self.covers.poll(ctx);
        self.tick();
        self.watch_config();
        self.top_bar(ctx);
        self.player_bar(ctx);
        self.status_line(ctx);
        self.sidebar(ctx);
        self.central(ctx);
        self.queue_window(ctx);
        self.lyrics_window(ctx);
        self.toast(ctx);
        self.handle_keys(ctx);
        let busy = self.playing || self.loading_search || self.loading_lyrics || self.loading_track;
        ctx.request_repaint_after(Duration::from_millis(if busy { 250 } else { 1000 }));
        if frame_debug() {
            report_frame(started.elapsed());
        }
    }
}

fn frame_debug() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("NAVELY_FRAME_DEBUG").is_ok())
}

fn report_frame(elapsed: Duration) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNT: AtomicU64 = AtomicU64::new(0);
    static TOTAL: AtomicU64 = AtomicU64::new(0);
    let micros = elapsed.as_micros() as u64;
    let total = TOTAL.fetch_add(micros, Ordering::Relaxed) + micros;
    let count = COUNT.fetch_add(1, Ordering::Relaxed) + 1;
    if count % 20 == 0 {
        eprintln!(
            "[frame] n={count} avg={:.2}ms last={:.2}ms",
            total as f64 / 1000.0 / count as f64,
            micros as f64 / 1000.0
        );
    }
}

pub fn dur_fmt(seconds: f32) -> String {
    let total = seconds.max(0.0) as u32;
    let minutes = total / 60;
    let secs = total % 60;
    if minutes >= 60 {
        format!("{}:{:02}:{:02}", minutes / 60, minutes % 60, secs)
    } else {
        format!("{minutes}:{secs:02}")
    }
}

pub fn long_dur(minutes: u64) -> String {
    let hours = minutes / 60;
    let rest = minutes % 60;
    if hours > 0 {
        format!("{hours}h {rest}m")
    } else {
        format!("{rest}m")
    }
}

