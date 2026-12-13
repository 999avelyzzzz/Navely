use crate::app::AlbumsKind;
use crate::model::{Album, Artist, Playlist, SearchResults, Song};

struct DemoAlbum {
    id: &'static str,
    title: &'static str,
    artist: &'static str,
    artist_id: &'static str,
    year: u32,
    genre: &'static str,
    tracks: u32,
}

const ALBUMS: &[DemoAlbum] = &[
    DemoAlbum { id: "al1", title: "Nightfall Etudes", artist: "Mireille Lune", artist_id: "ar1", year: 2024, genre: "Ambient", tracks: 7 },
    DemoAlbum { id: "al2", title: "Low Tide", artist: "Northwake", artist_id: "ar2", year: 2025, genre: "Indie", tracks: 6 },
    DemoAlbum { id: "al3", title: "Static Garden", artist: "Sable Court", artist_id: "ar3", year: 2023, genre: "Shoegaze", tracks: 8 },
    DemoAlbum { id: "al4", title: "Paper Moons", artist: "Paper Moons", artist_id: "ar4", year: 2025, genre: "Dream Pop", tracks: 6 },
    DemoAlbum { id: "al5", title: "Golden Hour", artist: "Ferra", artist_id: "ar5", year: 2022, genre: "Soul", tracks: 5 },
    DemoAlbum { id: "al6", title: "Nocturne 03", artist: "Mireille Lune", artist_id: "ar1", year: 2021, genre: "Ambient", tracks: 8 },
    DemoAlbum { id: "al7", title: "Cold Storage", artist: "Halo Static", artist_id: "ar6", year: 2024, genre: "Techno", tracks: 7 },
    DemoAlbum { id: "al8", title: "Salt", artist: "Ondine", artist_id: "ar7", year: 2020, genre: "Folk", tracks: 6 },
    DemoAlbum { id: "al9", title: "Slow Bloom", artist: "Velvet Hours", artist_id: "ar8", year: 2026, genre: "R&B", tracks: 6 },
    DemoAlbum { id: "al10", title: "Afterimage", artist: "Kite Season", artist_id: "ar9", year: 2024, genre: "Post Rock", tracks: 7 },
    DemoAlbum { id: "al11", title: "Rift", artist: "Halo Static", artist_id: "ar6", year: 2026, genre: "Techno", tracks: 5 },
    DemoAlbum { id: "al12", title: "Glasshouse", artist: "Nova Grey", artist_id: "ar10", year: 2025, genre: "Electronic", tracks: 6 },
];

const TRACKS: &[&str] = &[
    "Low Tide", "Harbour Lights", "Paper Moons", "Salt", "Slow Bloom", "Afterimage",
    "Rift", "Glasshouse", "Nocturne", "Half Light", "Static Garden", "Golden Hour",
    "Cold Storage", "Northbound", "Velvet", "Fade", "Drift", "Halo", "Sable",
    "Wander", "Ember", "Quiet Hours", "Rainshadow", "Blue Room", "Tessellate",
    "Undertow", "Signal", "Amber", "Distance", "Lantern", "Marrow", "Pale Fire",
];

struct DemoPlaylist {
    id: &'static str,
    name: &'static str,
    comment: &'static str,
    albums: &'static [usize],
}

const PLAYLISTS: &[DemoPlaylist] = &[
    DemoPlaylist { id: "pl1", name: "Late Night Drive", comment: "slow roads, no destination", albums: &[0, 3, 9] },
    DemoPlaylist { id: "pl2", name: "Deep Focus", comment: "no words, no distractions", albums: &[0, 5, 11] },
    DemoPlaylist { id: "pl3", name: "Sunday Morning", comment: "coffee, sunlight, nothing to do", albums: &[4, 7, 1] },
    DemoPlaylist { id: "pl4", name: "Warehouse", comment: "hard and cold", albums: &[6, 10] },
    DemoPlaylist { id: "pl5", name: "Soft Hours", comment: "for quiet rooms", albums: &[3, 8, 2] },
    DemoPlaylist { id: "pl6", name: "Long Way Home", comment: "post rock and patience", albums: &[9, 5] },
];

fn album_of(demo: &DemoAlbum) -> Album {
    Album {
        id: demo.id.to_string(),
        name: demo.title.to_string(),
        artist: demo.artist.to_string(),
        artist_id: demo.artist_id.to_string(),
        cover_id: format!("cov-{}", demo.id),
        song_count: demo.tracks,
        duration: (0..demo.tracks)
            .map(|i| song_seconds(demo, i))
            .sum(),
        year: demo.year,
        genre: demo.genre.to_string(),
    }
}

fn song_seconds(demo: &DemoAlbum, index: u32) -> u32 {
    let seed = demo.id.bytes().fold(0u32, |acc, b| acc.wrapping_add(b as u32));
    140 + (seed + index * 41) % 160
}

fn song_of(demo: &DemoAlbum, index: u32) -> Song {
    Song {
        id: format!("{}-{}", demo.id, index + 1),
        title: TRACKS[(TRACKS.len() * (demo.id.as_bytes()[2] as usize % 7) + index as usize) % TRACKS.len()]
            .to_string(),
        artist: demo.artist.to_string(),
        artist_id: demo.artist_id.to_string(),
        album: demo.title.to_string(),
        album_id: demo.id.to_string(),
        cover_id: format!("cov-{}", demo.id),
        duration: song_seconds(demo, index),
        track: index + 1,
        year: demo.year,
        genre: demo.genre.to_string(),
    }
}

fn songs_of(demo: &DemoAlbum) -> Vec<Song> {
    (0..demo.tracks).map(|i| song_of(demo, i)).collect()
}

pub fn albums(kind: AlbumsKind) -> Vec<Album> {
    let mut list: Vec<Album> = ALBUMS.iter().map(album_of).collect();
    match kind {
        AlbumsKind::Newest => list.sort_by(|a, b| b.year.cmp(&a.year)),
        AlbumsKind::Recent => list.reverse(),
        AlbumsKind::Frequent => list.sort_by(|a, b| b.song_count.cmp(&a.song_count)),
        AlbumsKind::Alphabetical => list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
    }
    list
}

pub fn random_songs() -> Vec<Song> {
    let mut out = Vec::new();
    for demo in ALBUMS {
        for index in 0..demo.tracks {
            out.push(song_of(demo, index));
        }
    }
    out.sort_by_key(|s| (s.id.clone(), s.track));
    out
}

pub fn album(id: &str) -> Option<(Album, Vec<Song>)> {
    ALBUMS
        .iter()
        .find(|a| a.id == id)
        .map(|a| (album_of(a), songs_of(a)))
}

pub fn artists() -> Vec<Artist> {
    let mut out: Vec<Artist> = Vec::new();
    for demo in ALBUMS {
        if let Some(existing) = out.iter_mut().find(|a| a.id == demo.artist_id) {
            existing.album_count += 1;
            existing.albums.push(album_of(demo));
        } else {
            out.push(Artist {
                id: demo.artist_id.to_string(),
                name: demo.artist.to_string(),
                album_count: 1,
                cover_id: format!("cov-{}", demo.id),
                albums: vec![album_of(demo)],
            });
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

pub fn artist(id: &str) -> Option<(Artist, Vec<Album>, Vec<Song>)> {
    let artist = artists().into_iter().find(|a| a.id == id)?;
    let songs: Vec<Song> = ALBUMS
        .iter()
        .filter(|a| a.artist_id == id)
        .flat_map(|a| songs_of(a).into_iter().take(3))
        .collect();
    let albums = artist.albums.clone();
    Some((artist, albums, songs))
}

pub fn playlists() -> Vec<Playlist> {
    PLAYLISTS
        .iter()
        .map(|p| {
            let songs: Vec<Song> = p
                .albums
                .iter()
                .filter_map(|i| ALBUMS.get(*i))
                .flat_map(|a| songs_of(a))
                .collect();
            Playlist {
                id: p.id.to_string(),
                name: p.name.to_string(),
                song_count: songs.len() as u32,
                duration: songs.iter().map(|s| s.duration).sum(),
                owner: "nav".to_string(),
                cover_id: songs.first().map(|s| s.cover_id.clone()).unwrap_or_default(),
                comment: p.comment.to_string(),
            }
        })
        .collect()
}

pub fn playlist(id: &str) -> Option<(String, Vec<Song>)> {
    PLAYLISTS.iter().find(|p| p.id == id).map(|p| {
        let songs: Vec<Song> = p
            .albums
            .iter()
            .filter_map(|i| ALBUMS.get(*i))
            .flat_map(|a| songs_of(a))
            .collect();
        (p.name.to_string(), songs)
    })
}

pub fn search(query: &str) -> SearchResults {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return SearchResults::default();
    }
    let songs: Vec<Song> = random_songs()
        .into_iter()
        .filter(|s| {
            s.title.to_lowercase().contains(&needle)
                || s.artist.to_lowercase().contains(&needle)
                || s.album.to_lowercase().contains(&needle)
                || s.genre.to_lowercase().contains(&needle)
        })
        .collect();
    SearchResults {
        songs,
        albums: ALBUMS
            .iter()
            .map(album_of)
            .filter(|a| {
                a.name.to_lowercase().contains(&needle)
                    || a.artist.to_lowercase().contains(&needle)
                    || a.genre.to_lowercase().contains(&needle)
            })
            .collect(),
        artists: artists()
            .into_iter()
            .filter(|a| a.name.to_lowercase().contains(&needle))
            .collect(),
    }
}
