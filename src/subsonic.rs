use std::io::Read;
use std::time::Duration;

use serde_json::Value;

use crate::model::{Album, Artist, ArtistInfo, Playlist, SearchResults, Song};

/// One agent for every request, so connections are kept open and reused.
pub fn agent() -> &'static ureq::Agent {
    static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::AgentBuilder::new()
            .max_idle_connections_per_host(8)
            .build()
    })
}

pub fn fetch_timeout(url: &str, seconds: u64) -> Result<Vec<u8>, String> {
    let response = agent()
        .get(url)
        .timeout(Duration::from_secs(seconds))
        .call()
        .map_err(|e| e.to_string())?;
    let mut buffer = Vec::new();
    response
        .into_reader()
        .read_to_end(&mut buffer)
        .map_err(|e| e.to_string())?;
    Ok(buffer)
}

#[derive(Clone)]
pub struct Client {
    pub base: String,
    pub user: String,
    pub pass: String,
}

fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn list(value: &Value, pointer: &str) -> Vec<Value> {
    value
        .pointer(pointer)
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default()
}

impl Client {
    pub fn new(url: &str, user: &str, pass: &str) -> Client {
        let mut base = url.trim().trim_end_matches('/').to_string();
        if !base.starts_with("http://") && !base.starts_with("https://") {
            base = format!("https://{base}");
        }
        Client {
            base,
            user: user.trim().to_string(),
            pass: pass.to_string(),
        }
    }

    fn auth(&self) -> Vec<(String, String)> {
        let salt = format!(
            "navely{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let token = format!("{:x}", md5::compute(format!("{}{}", self.pass, salt)));
        vec![
            ("u".to_string(), self.user.clone()),
            ("t".to_string(), token),
            ("s".to_string(), salt),
            ("v".to_string(), "1.16.1".to_string()),
            ("c".to_string(), "Navely".to_string()),
            ("f".to_string(), "json".to_string()),
        ]
    }

    fn url_with(&self, endpoint: &str, params: &[(&str, String)]) -> String {
        let mut query: Vec<String> = self
            .auth()
            .into_iter()
            .map(|(k, v)| format!("{}={}", k, encode(&v)))
            .collect();
        for (k, v) in params {
            query.push(format!("{}={}", k, encode(v)));
        }
        format!("{}/rest/{}.view?{}", self.base, endpoint, query.join("&"))
    }

    pub fn get(&self, endpoint: &str, params: &[(&str, String)]) -> Result<Value, String> {
        let url = self.url_with(endpoint, params);
        let response = agent()
            .get(&url)
            .timeout(Duration::from_secs(20))
            .call()
            .map_err(|e| e.to_string())?;
        let body: Value = response
            .into_string()
            .map_err(|e| e.to_string())
            .and_then(|text| serde_json::from_str(&text).map_err(|e| e.to_string()))?;
        let node = body
            .get("subsonic-response")
            .ok_or_else(|| "invalid server response".to_string())?;
        if node.get("status").and_then(|s| s.as_str()) == Some("ok") {
            Ok(node.clone())
        } else {
            Err(node
                .pointer("/error/message")
                .and_then(|m| m.as_str())
                .unwrap_or("server error")
                .to_string())
        }
    }

    pub fn stream_url(&self, id: &str, transcode: bool, bitrate: u32) -> String {
        let mut params = vec![("id", id.to_string())];
        if transcode {
            params.push(("format", "mp3".to_string()));
            params.push(("maxBitRate", bitrate.to_string()));
        }
        self.url_with("stream", &params)
    }

    pub fn cover_url(&self, id: &str, size: u32) -> String {
        self.url_with("getCoverArt", &[("id", id.to_string()), ("size", size.to_string())])
    }

    pub fn ping(&self) -> Result<String, String> {
        let node = self.get("ping", &[])?;
        let version = node
            .get("version")
            .and_then(|v| v.as_str())
            .unwrap_or("?");
        Ok(format!("connected · server v{version}"))
    }

    pub fn albums(&self, kind: &str, size: u32, offset: u32) -> Result<Vec<Album>, String> {
        let node = self.get(
            "getAlbumList2",
            &[
                ("type", kind.to_string()),
                ("size", size.to_string()),
                ("offset", offset.to_string()),
            ],
        )?;
        Ok(node
            .pointer("/albumList2/album")
            .and_then(|v| v.as_array())
            .map(|items| items.iter().map(Album::from_json).collect())
            .unwrap_or_default())
    }

    pub fn album(&self, id: &str) -> Result<(Album, Vec<Song>), String> {
        let node = self.get("getAlbum", &[("id", id.to_string())])?;
        let album_node = node.get("album").cloned().unwrap_or(Value::Null);
        let album = Album::from_json(&album_node);
        let songs = list(&album_node, "/song")
            .iter()
            .map(Song::from_json)
            .collect();
        Ok((album, songs))
    }

    pub fn artists(&self) -> Result<Vec<Artist>, String> {
        let node = self.get("getArtists", &[])?;
        let mut artists = Vec::new();
        for index in list(&node, "/artists/index") {
            for item in list(&index, "/artist") {
                artists.push(Artist::from_json(&item));
            }
        }
        Ok(artists)
    }

    pub fn artist(&self, id: &str) -> Result<(Artist, Vec<Album>, Vec<Song>), String> {
        let node = self.get("getArtist", &[("id", id.to_string())])?;
        let artist_node = node.get("artist").cloned().unwrap_or(Value::Null);
        let artist = Artist::from_json(&artist_node);
        let albums: Vec<Album> = list(&artist_node, "/album")
            .iter()
            .map(Album::from_json)
            .collect();
        let songs = if artist.name.is_empty() {
            Vec::new()
        } else {
            self.top_songs(&artist.name, 10).unwrap_or_default()
        };
        Ok((artist, albums, songs))
    }

    /// Biography and similar artists, when the server has them.
    pub fn artist_info(&self, id: &str) -> Result<ArtistInfo, String> {
        let node = self.get("getArtistInfo2", &[("id", id.to_string())])?;
        let info = node.get("artistInfo2").cloned().unwrap_or(Value::Null);
        Ok(ArtistInfo::from_json(&info))
    }

    pub fn top_songs(&self, artist: &str, count: u32) -> Result<Vec<Song>, String> {
        let node = self.get(
            "getTopSongs",
            &[("artist", artist.to_string()), ("count", count.to_string())],
        )?;
        Ok(list(&node, "/topSongs/song")
            .iter()
            .map(Song::from_json)
            .collect())
    }

    /// Everything the user starred, with the server as the source of truth.
    pub fn starred(&self) -> Result<(Vec<Song>, Vec<Album>, Vec<Artist>), String> {
        let node = self.get("getStarred2", &[])?;
        let songs = list(&node, "/starred2/song")
            .iter()
            .map(Song::from_json)
            .collect();
        let albums = list(&node, "/starred2/album")
            .iter()
            .map(Album::from_json)
            .collect();
        let artists = list(&node, "/starred2/artist")
            .iter()
            .map(Artist::from_json)
            .collect();
        Ok((songs, albums, artists))
    }

    pub fn star(&self, id: &str, value: bool) -> Result<(), String> {
        let endpoint = if value { "star" } else { "unstar" };
        self.get(endpoint, &[("id", id.to_string())])?;
        Ok(())
    }

    pub fn random_songs(&self, size: u32) -> Result<Vec<Song>, String> {
        let node = self.get("getRandomSongs", &[("size", size.to_string())])?;
        Ok(list(&node, "/randomSongs/song")
            .iter()
            .map(Song::from_json)
            .collect())
    }

    pub fn playlists(&self) -> Result<Vec<Playlist>, String> {
        let node = self.get("getPlaylists", &[])?;
        Ok(list(&node, "/playlists/playlist")
            .iter()
            .map(Playlist::from_json)
            .collect())
    }

    pub fn playlist(&self, id: &str) -> Result<(String, Vec<Song>), String> {
        let node = self.get("getPlaylist", &[("id", id.to_string())])?;
        let playlist_node = node.get("playlist").cloned().unwrap_or(Value::Null);
        let name = crate::model::text(&playlist_node, "name");
        let songs = list(&playlist_node, "/entry")
            .iter()
            .map(Song::from_json)
            .collect();
        Ok((name, songs))
    }

    pub fn search(&self, query: &str) -> Result<SearchResults, String> {
        let node = self.get(
            "search3",
            &[
                ("query", query.to_string()),
                ("songCount", "60".to_string()),
                ("albumCount", "40".to_string()),
                ("artistCount", "40".to_string()),
            ],
        )?;
        let result = node.get("searchResult3").cloned().unwrap_or(Value::Null);
        Ok(SearchResults {
            songs: list(&result, "/song").iter().map(Song::from_json).collect(),
            albums: list(&result, "/album").iter().map(Album::from_json).collect(),
            artists: list(&result, "/artist").iter().map(Artist::from_json).collect(),
        })
    }
}

#[derive(Clone, Debug)]
pub struct LyricLine {
    pub start: u64,
    pub text: String,
}

#[derive(Clone, Debug, Default)]
pub struct Lyrics {
    pub synced: bool,
    pub lines: Vec<LyricLine>,
}

fn stamp_ms(text: &str) -> Option<u64> {
    let (minutes, rest) = text.split_once(':')?;
    let minutes: u64 = minutes.trim().parse().ok()?;
    let (seconds, fraction) = match rest.split_once('.') {
        Some((seconds, fraction)) => (seconds, Some(fraction)),
        None => (rest, None),
    };
    let seconds: u64 = seconds.trim().parse().ok()?;
    let millis = match fraction {
        Some(fraction) => {
            let digits: String = fraction.chars().filter(|ch| ch.is_ascii_digit()).collect();
            let value: u64 = digits.parse().ok()?;
            match digits.len() {
                1 => value * 100,
                2 => value * 10,
                _ => value.min(999),
            }
        }
        None => 0,
    };
    Some(minutes * 60_000 + seconds * 1000 + millis)
}

impl Lyrics {
    /// OpenSubsonic `lyricsList.structuredLyrics`, with millisecond starts.
    pub fn from_structured(node: &Value) -> Option<Lyrics> {
        let list = node.pointer("/lyricsList/structuredLyrics")?;
        let entries: Vec<&Value> = match list {
            Value::Array(items) => items.iter().collect(),
            Value::Object(_) => vec![list],
            _ => return None,
        };
        for entry in entries {
            let synced = entry
                .get("synced")
                .and_then(|value| value.as_bool())
                .unwrap_or(true);
            let mut lines: Vec<LyricLine> = entry
                .get("line")
                .and_then(|value| value.as_array())
                .map(|items| {
                    items
                        .iter()
                        .map(|item| LyricLine {
                            start: item.get("start").and_then(|v| v.as_u64()).unwrap_or(0),
                            text: item
                                .get("value")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            lines.retain(|line| !line.text.trim().is_empty());
            if lines.is_empty() {
                continue;
            }
            if synced {
                lines.sort_by_key(|line| line.start);
            } else {
                for line in lines.iter_mut() {
                    line.start = 0;
                }
            }
            let synced = synced && lines.iter().any(|line| line.start > 0);
            return Some(Lyrics { synced, lines });
        }
        None
    }

    /// Plain text or an `.lrc` file with `[mm:ss.xx]` stamps.
    pub fn from_text(text: &str) -> Lyrics {
        let mut lines: Vec<LyricLine> = Vec::new();
        let mut synced = false;
        for raw in text.lines() {
            let mut rest = raw.trim();
            let mut stamps: Vec<u64> = Vec::new();
            while let Some(after) = rest.strip_prefix('[') {
                let Some(end) = after.find(']') else { break };
                match stamp_ms(&after[..end]) {
                    Some(ms) => {
                        stamps.push(ms);
                        rest = after[end + 1..].trim_start();
                    }
                    None => {
                        rest = "";
                        break;
                    }
                }
            }
            if stamps.is_empty() {
                lines.push(LyricLine {
                    start: 0,
                    text: rest.trim().to_string(),
                });
                continue;
            }
            synced = true;
            let text = rest.trim().to_string();
            for start in stamps {
                lines.push(LyricLine {
                    start,
                    text: text.clone(),
                });
            }
        }
        if synced {
            lines.sort_by_key(|line| line.start);
        }
        while lines.first().map(|line| line.text.trim().is_empty()).unwrap_or(false) {
            lines.remove(0);
        }
        while lines.last().map(|line| line.text.trim().is_empty()).unwrap_or(false) {
            lines.pop();
        }
        Lyrics { synced, lines }
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn index_at(&self, ms: u64) -> Option<usize> {
        if !self.synced {
            return None;
        }
        let mut found = None;
        for (index, line) in self.lines.iter().enumerate() {
            if line.start <= ms {
                found = Some(index);
            } else {
                break;
            }
        }
        found
    }
}

impl Client {
    /// Lyrics of one song: OpenSubsonic structured lyrics first, then the
    /// legacy `getLyrics` text (Navidrome keeps the `.lrc` content there).
    pub fn lyrics(&self, id: &str, artist: &str, title: &str) -> Result<Lyrics, String> {
        if let Ok(node) = self.get("getLyricsBySongId", &[("id", id.to_string())]) {
            if let Some(lyrics) = Lyrics::from_structured(&node) {
                if !lyrics.is_empty() {
                    return Ok(lyrics);
                }
            }
        }
        let node = self.get(
            "getLyrics",
            &[
                ("artist", artist.to_string()),
                ("title", title.to_string()),
            ],
        )?;
        let text = node
            .pointer("/lyrics/value")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        Ok(Lyrics::from_text(text))
    }
}
