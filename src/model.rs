use serde_json::Value;

pub fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string()
}

pub fn number(value: &Value, key: &str) -> u32 {
    value.get(key).and_then(|v| v.as_u64()).unwrap_or(0) as u32
}

/// Some servers leave `coverArt` empty; fall back to the album or the item itself.
pub fn cover_of(value: &Value) -> String {
    for key in ["coverArt", "albumId"] {
        let found = text(value, key);
        if !found.is_empty() {
            return found;
        }
    }
    text(value, "id")
}

#[derive(Clone, Debug, Default)]
#[allow(dead_code)]
pub struct Song {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub artist_id: String,
    pub album: String,
    pub album_id: String,
    pub cover_id: String,
    pub duration: u32,
    pub track: u32,
    pub year: u32,
    pub genre: String,
}

impl Song {
    pub fn from_json(value: &Value) -> Song {
        Song {
            id: text(value, "id"),
            title: text(value, "title"),
            artist: text(value, "artist"),
            artist_id: text(value, "artistId"),
            album: text(value, "album"),
            album_id: text(value, "albumId"),
            cover_id: cover_of(value),
            duration: number(value, "duration"),
            track: number(value, "track"),
            year: number(value, "year"),
            genre: text(value, "genre"),
        }
    }
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default)]
pub struct Album {
    pub id: String,
    pub name: String,
    pub artist: String,
    pub artist_id: String,
    pub cover_id: String,
    pub song_count: u32,
    pub duration: u32,
    pub year: u32,
    pub genre: String,
}

impl Album {
    pub fn from_json(value: &Value) -> Album {
        Album {
            id: text(value, "id"),
            name: text(value, "name").or_else_fallback(text(value, "title")),
            artist: text(value, "artist"),
            artist_id: text(value, "artistId"),
            cover_id: cover_of(value),
            song_count: number(value, "songCount"),
            duration: number(value, "duration"),
            year: number(value, "year"),
            genre: text(value, "genre"),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Artist {
    pub id: String,
    pub name: String,
    pub album_count: u32,
    pub cover_id: String,
    pub albums: Vec<Album>,
}

impl Artist {
    pub fn from_json(value: &Value) -> Artist {
        Artist {
            id: text(value, "id"),
            name: text(value, "name"),
            album_count: number(value, "albumCount"),
            cover_id: text(value, "coverArt"),
            albums: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StarKind {
    Song,
    Album,
    Artist,
}

#[derive(Clone, Debug, Default)]
pub struct Starred {
    pub songs: Vec<Song>,
    pub albums: Vec<Album>,
    pub artists: Vec<Artist>,
}

#[derive(Clone, Debug, Default)]
pub struct ArtistInfo {
    pub biography: String,
    pub similar: Vec<Artist>,
}

impl ArtistInfo {
    pub fn from_json(value: &Value) -> ArtistInfo {
        let similar = value
            .get("similarArtist")
            .and_then(|v| v.as_array())
            .map(|items| items.iter().map(Artist::from_json).collect())
            .unwrap_or_default();
        ArtistInfo {
            biography: text(value, "biography"),
            similar,
        }
    }
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub song_count: u32,
    pub duration: u32,
    pub owner: String,
    pub cover_id: String,
    pub comment: String,
}

impl Playlist {
    pub fn from_json(value: &Value) -> Playlist {
        Playlist {
            id: text(value, "id"),
            name: text(value, "name"),
            song_count: number(value, "songCount"),
            duration: number(value, "duration"),
            owner: text(value, "owner"),
            cover_id: text(value, "coverArt"),
            comment: text(value, "comment"),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct SearchResults {
    pub songs: Vec<Song>,
    pub albums: Vec<Album>,
    pub artists: Vec<Artist>,
}

trait Fallback {
    fn or_else_fallback(self, other: String) -> String;
}

impl Fallback for String {
    fn or_else_fallback(self, other: String) -> String {
        if self.is_empty() {
            other
        } else {
            self
        }
    }
}
