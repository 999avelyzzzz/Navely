//! Fonts installed on the system, read with fontconfig.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone)]
pub struct OsFont {
    pub family: String,
    pub path: PathBuf,
    pub mono: bool,
}

fn style_rank(style: &str) -> u8 {
    let lower = style.to_lowercase();
    if lower.contains("regular") {
        0
    } else if lower.contains("book") {
        1
    } else if lower.contains("roman") {
        2
    } else if lower.contains("medium") {
        3
    } else {
        4
    }
}

fn font_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = dirs::home_dir() {
        dirs.push(home.join(".local/share/fonts"));
        dirs.push(home.join(".fonts"));
    }
    dirs.push(PathBuf::from("/run/current-system/sw/share/fonts"));
    dirs.push(PathBuf::from("/usr/share/fonts"));
    dirs.push(PathBuf::from("/usr/local/share/fonts"));
    dirs
}

fn scan_dir(dir: &Path, found: &mut BTreeMap<String, (u8, OsFont)>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            scan_dir(&path, found);
            continue;
        }
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("")
            .to_lowercase();
        if extension != "ttf" && extension != "otf" {
            continue;
        }
        let Some(family) = path.file_stem().and_then(|value| value.to_str()) else {
            continue;
        };
        let family = family.to_string();
        let lower = family.to_lowercase();
        let mono = lower.contains("mono") || lower.contains("code");
        if !found.contains_key(&family) {
            found.insert(
                family.clone(),
                (
                    style_rank(&family),
                    OsFont {
                        family,
                        path,
                        mono,
                    },
                ),
            );
        }
    }
}

/// Every family that fontconfig reports, one file each (regular style first).
pub fn list() -> Vec<OsFont> {
    let mut best: BTreeMap<String, (u8, OsFont)> = BTreeMap::new();
    if let Ok(output) = Command::new("fc-list")
        .args(["--format", "%{family[0]}\t%{file}\t%{spacing}\t%{style}\n"])
        .output()
    {
        if output.status.success() {
            for line in String::from_utf8_lossy(&output.stdout).lines() {
                let mut parts = line.split('\t');
                let family = parts.next().unwrap_or("").trim().to_string();
                let path = PathBuf::from(parts.next().unwrap_or("").trim());
                let spacing = parts.next().unwrap_or("").trim().to_string();
                let style = parts.next().unwrap_or("").trim();
                if family.is_empty() || family.starts_with('.') || path.as_os_str().is_empty() {
                    continue;
                }
                let rank = style_rank(style);
                let mono = spacing.starts_with('1');
                match best.get(&family) {
                    Some((existing, _)) if *existing <= rank => {}
                    _ => {
                        best.insert(
                            family.clone(),
                            (
                                rank,
                                OsFont {
                                    family,
                                    path,
                                    mono,
                                },
                            ),
                        );
                    }
                }
            }
        }
    }
    if best.is_empty() {
        for dir in font_dirs() {
            scan_dir(&dir, &mut best);
        }
    }
    best.into_values().map(|(_, font)| font).collect()
}

/// File of one family, or None when the family is not installed.
pub fn find(family: &str) -> Option<PathBuf> {
    if family.trim().is_empty() {
        return None;
    }
    list()
        .into_iter()
        .find(|font| font.family == family)
        .map(|font| font.path)
}
