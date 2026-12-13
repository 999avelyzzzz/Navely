//! Online lyrics sources: Genius first, then LRCLIB.

use std::time::Duration;

use serde_json::Value;

use crate::subsonic::{Client, Lyrics};

const UA: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0 Safari/537.36";

fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn get_text(url: &str, accept: &str, user_agent: &str) -> Option<String> {
    let response = ureq::get(url)
        .timeout(Duration::from_secs(15))
        .set("User-Agent", user_agent)
        .set("Accept", accept)
        .call()
        .ok()?;
    response.into_string().ok()
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let Some(end) = rest.find(';').filter(|end| *end <= 8) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let entity = &rest[1..end];
        let replacement: Option<String> = match entity {
            "amp" => Some("&".to_string()),
            "lt" => Some("<".to_string()),
            "gt" => Some(">".to_string()),
            "quot" => Some("\"".to_string()),
            "apos" => Some("'".to_string()),
            "nbsp" => Some(" ".to_string()),
            _ => {
                let numeric = entity
                    .strip_prefix("#x")
                    .or_else(|| entity.strip_prefix("#X"))
                    .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                    .or_else(|| {
                        entity
                            .strip_prefix('#')
                            .and_then(|digits| digits.parse::<u32>().ok())
                    });
                numeric.and_then(char::from_u32).map(|ch| ch.to_string())
            }
        };
        match replacement {
            Some(text) => out.push_str(&text),
            None => out.push_str(&rest[..=end]),
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

fn strip_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let Some(end) = rest.find('>') else { break };
        let tag = rest[1..end].trim().to_lowercase();
        if tag.starts_with("br") || tag.starts_with("/p") || tag.starts_with("/div") {
            out.push('\n');
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

fn junk_line(line: &str) -> bool {
    if line.is_empty() {
        return false;
    }
    if line.chars().all(|ch| ch.is_ascii_digit()) {
        return true;
    }
    let lower = line.to_lowercase();
    let languages = [
        "Русский",
        "Español",
        "Português",
        "Italiano",
        "Türkçe",
        "Deutsch",
        "Français",
        "Nederlands",
        "Polski",
        "日本語",
        "한국어",
    ];
    lower.contains("contributor")
        || lower == "translations"
        || lower.contains("you might also like")
        || lower.contains("read more")
        || lower.contains("embed")
        || languages.iter().any(|name| line.contains(name))
}

fn clean_block(block: &str) -> String {
    let text = strip_tags(&block.replace("<br/>", "\n").replace("<br />", "\n"));
    let mut lines: Vec<String> = Vec::new();
    for raw in text.lines() {
        let line = unescape(raw).trim().to_string();
        if junk_line(&line) {
            continue;
        }
        lines.push(line);
    }
    while lines.first().map(|line| line.is_empty()).unwrap_or(false) {
        lines.remove(0);
    }
    lines.join("\n")
}

/// Genius: search the song, then read the lyrics container of its page.
pub fn genius(artist: &str, title: &str) -> Option<Lyrics> {
    let query = encode(&format!("{artist} {title}"));
    let body = get_text(
        &format!("https://genius.com/api/search/song?q={query}"),
        "application/json",
        UA,
    )?;
    let json: Value = serde_json::from_str(&body).ok()?;
    let hits = json
        .pointer("/response/sections/0/hits")
        .and_then(|hits| hits.as_array())?;
    let url = hits
        .iter()
        .filter_map(|hit| hit.pointer("/result/url").and_then(|url| url.as_str()))
        .next()?;
    let html = get_text(url, "text/html", UA)?;
    let marker = "data-lyrics-container=\"true\"";
    let mut blocks: Vec<String> = Vec::new();
    let mut rest = html.as_str();
    while let Some(start) = rest.find(marker) {
        let after = &rest[start + marker.len()..];
        let Some(tag_end) = after.find('>') else { break };
        let content = &after[tag_end + 1..];
        let end = content.find("</div>").unwrap_or(content.len().min(40_000));
        blocks.push(clean_block(&content[..end]));
        rest = &content[end.min(content.len())..];
    }
    let mut out = blocks.first().cloned().unwrap_or_default();
    if out.lines().count() < 3 {
        for block in blocks.iter().skip(1) {
            out.push_str(block);
            out.push('\n');
        }
    }
    let mut blocks: Vec<&str> = out.lines().collect();
    while blocks.first().map(|line| line.trim().is_empty()).unwrap_or(false) {
        blocks.remove(0);
    }
    while blocks.last().map(|line| line.trim().is_empty()).unwrap_or(false) {
        blocks.pop();
    }
    let lyrics = Lyrics::from_text(&blocks.join("\n"));
    if lyrics.is_empty() {
        None
    } else {
        Some(lyrics)
    }
}

fn from_lrclib(value: &Value) -> Option<Lyrics> {
    if value
        .get("instrumental")
        .and_then(|flag| flag.as_bool())
        .unwrap_or(false)
    {
        return None;
    }
    let text = value
        .get("syncedLyrics")
        .and_then(|text| text.as_str())
        .or_else(|| value.get("plainLyrics").and_then(|text| text.as_str()))?;
    let lyrics = Lyrics::from_text(text);
    if lyrics.is_empty() {
        None
    } else {
        Some(lyrics)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Server,
    Genius,
    Lrclib,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Source::Server => "navidrome",
            Source::Genius => "genius",
            Source::Lrclib => "lrclib",
        }
    }
}

/// Drop version tags: "Song (Remastered 2011)" becomes "Song".
fn clean_title(title: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for ch in title.chars() {
        match ch {
            '(' | '[' => depth += 1,
            ')' | ']' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    let trimmed = out.split(" - ").next().unwrap_or(&out);
    let lower = trimmed.to_lowercase();
    let cut = [" feat. ", " feat ", " ft. "]
        .iter()
        .filter_map(|mark| lower.find(mark))
        .min();
    let base = match cut {
        Some(index) => &trimmed[..index],
        None => trimmed,
    };
    base.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Navidrome first, then Genius, then LRCLIB.
pub fn resolve(
    client: Option<&Client>,
    id: &str,
    artist: &str,
    title: &str,
    duration: u32,
) -> Option<(Source, Lyrics)> {
    if let Some(client) = client {
        if let Ok(lyrics) = client.lyrics(id, artist, title) {
            if !lyrics.is_empty() {
                return Some((Source::Server, lyrics));
            }
        }
    }
    let cleaned = clean_title(title);
    let titles = [title.to_string(), cleaned];
    for candidate in &titles {
        if candidate.trim().is_empty() {
            continue;
        }
        if let Some(lyrics) = genius(artist, candidate) {
            return Some((Source::Genius, lyrics));
        }
    }
    for candidate in &titles {
        if candidate.trim().is_empty() {
            continue;
        }
        if let Some(lyrics) = lrclib(artist, candidate, duration) {
            return Some((Source::Lrclib, lyrics));
        }
    }
    None
}

/// LRCLIB: exact match first, then a search for the best entry.
pub fn lrclib(artist: &str, title: &str, duration: u32) -> Option<Lyrics> {
    let ua = "Navely/0.1.0 (https://github.com/999avelyzzzz/Navely)";
    let url = format!(
        "https://lrclib.net/api/get?artist_name={}&track_name={}&duration={}",
        encode(artist),
        encode(title),
        duration
    );
    if let Some(body) = get_text(&url, "application/json", ua) {
        if let Ok(value) = serde_json::from_str::<Value>(&body) {
            if let Some(lyrics) = from_lrclib(&value) {
                return Some(lyrics);
            }
        }
    }
    let search = format!("https://lrclib.net/api/search?q={}", encode(&format!("{artist} {title}")));
    let body = get_text(&search, "application/json", ua)?;
    let values: Value = serde_json::from_str(&body).ok()?;
    values
        .as_array()?
        .iter()
        .find_map(from_lrclib)
}
