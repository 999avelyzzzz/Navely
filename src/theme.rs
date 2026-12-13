use egui::{Color32, FontId, Rounding, Stroke, TextStyle, Vec2};
use std::collections::HashMap;
use std::path::PathBuf;

pub const ACCENTS: &[(&str, [u8; 3])] = &[
    ("rose", [182, 108, 126]),
    ("peach", [232, 193, 160]),
    ("violet", [139, 123, 216]),
    ("teal", [79, 179, 165]),
    ("blue", [91, 141, 239]),
    ("amber", [216, 166, 87]),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum ThemeKind {
    Tui,
    Gui,
    Noctalia,
}

/// Letter case used for names and labels.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum TextCase {
    Lower,
    #[default]
    Title,
    Upper,
}

impl TextCase {
    pub fn apply(self, text: &str) -> String {
        match self {
            TextCase::Lower => text.to_lowercase(),
            TextCase::Upper => text.to_uppercase(),
            TextCase::Title => {
                let mut out = String::with_capacity(text.len());
                let mut first = true;
                for ch in text.chars() {
                    if first && ch.is_alphabetic() {
                        out.extend(ch.to_uppercase());
                        first = false;
                    } else {
                        out.push(ch);
                    }
                }
                out
            }
        }
    }
}

pub fn shade(color: Color32, factor: f32) -> Color32 {
    let f = factor.clamp(0.0, 2.0);
    Color32::from_rgb(
        (color.r() as f32 * f).min(255.0) as u8,
        (color.g() as f32 * f).min(255.0) as u8,
        (color.b() as f32 * f).min(255.0) as u8,
    )
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(lerp(a.r(), b.r()), lerp(a.g(), b.g()), lerp(a.b(), b.b()))
}

pub fn lift(color: Color32, amount: u8) -> Color32 {
    Color32::from_rgb(
        color.r().saturating_add(amount),
        color.g().saturating_add(amount),
        color.b().saturating_add(amount),
    )
}

#[derive(Clone)]
pub struct Theme {
    pub kind: ThemeKind,
    pub mono: bool,
    pub bg: Color32,
    pub panel: Color32,
    pub panel_alt: Color32,
    pub border: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub accent: Color32,
    pub accent_text: Color32,
    pub hover: Color32,
    pub radius: f32,
    pub font_scale: f32,
    pub borders: bool,
    pub cover_art: bool,
    pub compact: bool,
    pub case: TextCase,
}

impl Theme {
    pub fn build(
        kind: ThemeKind,
        accent: [u8; 3],
        tone: u8,
        radius: f32,
        font_scale: f32,
        borders: bool,
        cover_art: bool,
        compact: bool,
        case: TextCase,
    ) -> Self {
        let accent = Color32::from_rgb(accent[0], accent[1], accent[2]);
        let tone = tone as u8 / 2;
        let palette = if kind == ThemeKind::Noctalia {
            ThemeKind::Gui
        } else {
            kind
        };
        match palette {
            ThemeKind::Tui => Theme {
                kind,
                mono: true,
                bg: Color32::from_rgb(5 + tone, 4 + tone, 5 + tone),
                panel: Color32::from_rgb(12 + tone, 9 + tone, 11 + tone),
                panel_alt: Color32::from_rgb(22 + tone, 17 + tone, 19 + tone),
                border: shade(accent, 0.36),
                text: Color32::from_rgb(234, 227, 228),
                dim: Color32::from_rgb(148, 132, 137),
                accent,
                accent_text: Color32::from_rgb(9, 6, 7),
                hover: shade(accent, 0.18),
                radius: 0.0,
                font_scale,
                borders,
                cover_art,
                compact,
                case,
            },
            _ => Theme {
                kind,
                mono: false,
                bg: Color32::from_rgb(9 + tone, 9 + tone, 12 + tone),
                panel: Color32::from_rgb(17 + tone, 17 + tone, 21 + tone),
                panel_alt: Color32::from_rgb(26 + tone, 26 + tone, 32 + tone),
                border: Color32::from_rgb(36 + tone, 36 + tone, 44 + tone),
                text: Color32::from_rgb(246, 246, 250),
                dim: Color32::from_rgb(144, 144, 158),
                accent,
                accent_text: Color32::from_rgb(14, 12, 16),
                hover: lift(Color32::from_rgb(26 + tone, 26 + tone, 32 + tone), 12),
                radius: radius.clamp(8.0, 20.0),
                font_scale,
                borders,
                cover_art,
                compact,
                case,
            },
        }
    }

    /// Letter case for names and labels.
    pub fn name(&self, text: &str) -> String {
        self.case.apply(text)
    }

    pub fn f(&self, size: f32) -> FontId {
        let size = (size * self.font_scale).max(8.0);
        if self.mono {
            FontId::monospace(size)
        } else {
            FontId::proportional(size)
        }
    }

    pub fn rounding(&self) -> Rounding {
        Rounding::same(self.radius)
    }

    pub fn is_tui(&self) -> bool {
        self.kind == ThemeKind::Tui
    }

    /// Corners of covers and cards: square in the terminal look.
    pub fn card_rounding(&self) -> Rounding {
        if self.is_tui() {
            Rounding::same(0.0)
        } else {
            Rounding::same((self.radius + 2.0).clamp(8.0, 18.0))
        }
    }

    /// Soft drop shadow for raised panels; the terminal look has none.
    pub fn shadow(&self) -> Option<egui::epaint::Shadow> {
        if self.is_tui() {
            return None;
        }
        Some(egui::epaint::Shadow {
            offset: Vec2::new(0.0, 8.0),
            blur: 22.0,
            spread: 0.0,
            color: Color32::from_black_alpha(80),
        })
    }


    pub fn outline(&self) -> Option<Stroke> {
        if self.borders || self.kind == ThemeKind::Tui {
            Some(Stroke::new(1.0_f32, self.border))
        } else {
            None
        }
    }

    pub fn style(&self) -> egui::Style {
        let mut style = egui::Style::default();
        let mut visuals = egui::Visuals::dark();

        visuals.panel_fill = self.bg;
        visuals.window_fill = self.panel;
        visuals.extreme_bg_color = self.panel_alt;
        visuals.faint_bg_color = self.panel_alt;
        visuals.window_stroke = Stroke::new(1.0_f32, self.border);
        visuals.selection.bg_fill = shade(self.accent, 0.45);
        visuals.selection.stroke = Stroke::new(1.0_f32, self.text);
        visuals.hyperlink_color = self.accent;
        visuals.override_text_color = Some(self.text);

        visuals.widgets.noninteractive.bg_fill = self.panel;
        visuals.widgets.noninteractive.weak_bg_fill = self.panel;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, self.border);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, self.text);
        visuals.widgets.noninteractive.rounding = self.rounding();

        visuals.widgets.inactive.bg_fill = self.panel_alt;
        visuals.widgets.inactive.weak_bg_fill = self.panel_alt;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, self.border);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, self.text);
        visuals.widgets.inactive.rounding = self.rounding();

        visuals.widgets.hovered.bg_fill = self.hover;
        visuals.widgets.hovered.weak_bg_fill = self.hover;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, self.accent);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, self.text);
        visuals.widgets.hovered.rounding = self.rounding();

        visuals.widgets.active.bg_fill = shade(self.accent, 0.5);
        visuals.widgets.active.weak_bg_fill = shade(self.accent, 0.5);
        visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, self.accent);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, self.text);
        visuals.widgets.active.rounding = self.rounding();

        style.visuals = visuals;
        style.spacing.item_spacing = if self.compact {
            egui::vec2(6.0, 6.0)
        } else {
            egui::vec2(10.0, 10.0)
        };
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        style.text_styles = [
            (TextStyle::Small, self.f(11.0)),
            (TextStyle::Body, self.f(14.0)),
            (TextStyle::Button, self.f(13.0)),
            (TextStyle::Heading, self.f(22.0)),
            (TextStyle::Monospace, FontId::monospace(13.0 * self.font_scale)),
        ]
        .into();
        style
    }
}

/// Colors taken from Noctalia's GTK4 stylesheet.
pub struct Noctalia {
    pub bg: Color32,
    pub panel: Color32,
    pub panel_alt: Color32,
    pub border: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub accent: Color32,
    pub accent_text: Color32,
    pub hover: Color32,
}

pub fn noctalia_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("gtk-4.0")
        .join("noctalia.css")
}

fn css_map(css: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in css.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("@define-color") {
            let rest = rest.trim();
            if let Some((name, value)) = rest.split_once(char::is_whitespace) {
                let value = value.trim().trim_end_matches(';').trim();
                let name = name.trim();
                if !name.is_empty() && !value.is_empty() {
                    map.insert(name.to_lowercase(), value.to_string());
                }
            }
        } else if let Some(rest) = line.strip_prefix("--") {
            if let Some((name, value)) = rest.split_once(':') {
                let value = value.trim().trim_end_matches(';').trim();
                let name = name.trim();
                if !name.is_empty() && !value.is_empty() {
                    map.insert(name.to_lowercase(), value.to_string());
                }
            }
        }
    }
    map
}

fn css_value(map: &HashMap<String, String>, key: &str) -> Option<String> {
    let mut value = map.get(key)?.clone();
    for _ in 0..6 {
        if let Some(next) = value.strip_prefix('@') {
            value = map.get(&next.trim().to_lowercase())?.clone();
        } else if let Some(next) = value.strip_prefix("--") {
            value = map.get(&next.trim().to_lowercase())?.clone();
        } else {
            break;
        }
    }
    Some(value)
}

fn css_color(map: &HashMap<String, String>, names: &[&str]) -> Option<Color32> {
    names
        .iter()
        .find_map(|name| css_value(map, name).and_then(|value| parse_color(&value)))
}

fn parse_color(text: &str) -> Option<Color32> {
    let text = text.trim();
    if let Some(hex) = text.strip_prefix('#') {
        let digits: Vec<u8> = hex
            .chars()
            .map(|ch| ch.to_digit(16).map(|d| d as u8))
            .collect::<Option<Vec<u8>>>()?;
        let byte = |index: usize| -> u8 {
            if digits.len() <= 4 {
                digits[index] * 17
            } else {
                digits[index * 2] * 16 + digits[index * 2 + 1]
            }
        };
        return match digits.len() {
            3 | 4 => Some(Color32::from_rgb(byte(0), byte(1), byte(2))),
            6 | 8 => Some(Color32::from_rgb(byte(0), byte(1), byte(2))),
            _ => None,
        };
    }
    let inner = text
        .strip_prefix("rgba(")
        .or_else(|| text.strip_prefix("rgb("))?
        .trim_end_matches(')');
    let parts: Vec<f32> = inner
        .split(',')
        .filter_map(|part| part.trim().parse::<f32>().ok())
        .collect();
    if parts.len() < 3 {
        return None;
    }
    Some(Color32::from_rgb(
        parts[0].clamp(0.0, 255.0) as u8,
        parts[1].clamp(0.0, 255.0) as u8,
        parts[2].clamp(0.0, 255.0) as u8,
    ))
}

fn readable_on(color: Color32) -> Color32 {
    let luma = 0.299 * color.r() as f32 + 0.587 * color.g() as f32 + 0.114 * color.b() as f32;
    if luma > 150.0 {
        Color32::from_rgb(18, 14, 22)
    } else {
        Color32::from_rgb(245, 243, 248)
    }
}

impl Theme {
    /// Theme built from Noctalia's GTK4 colors.
    pub fn from_noctalia(
        noctalia: &Noctalia,
        radius: f32,
        font_scale: f32,
        borders: bool,
        cover_art: bool,
        compact: bool,
        case: TextCase,
    ) -> Theme {
        Theme {
            kind: ThemeKind::Noctalia,
            mono: false,
            bg: noctalia.bg,
            panel: noctalia.panel,
            panel_alt: noctalia.panel_alt,
            border: noctalia.border,
            text: noctalia.text,
            dim: noctalia.dim,
            accent: noctalia.accent,
            accent_text: noctalia.accent_text,
            hover: noctalia.hover,
            radius: radius.clamp(0.0, 24.0),
            font_scale,
            borders,
            cover_art,
            compact,
            case,
        }
    }
}

impl Noctalia {
    /// Read the colors of a GTK4 stylesheet. Returns None when it has no colors.
    pub fn from_css(css: &str) -> Option<Noctalia> {
        let map = css_map(css);
        if map.is_empty() {
            return None;
        }
        let text = css_color(&map, &["window_fg_color", "theme_fg_color", "view_fg_color", "fg_color"])
            .or_else(|| css_color(&map, &["view_bg_color", "window_bg_color"]).map(readable_on))?;
        let bg = css_color(
            &map,
            &["window_bg_color", "theme_bg_color", "view_bg_color", "dialog_bg_color", "headerbar_bg_color"],
        )
        .unwrap_or(Color32::from_rgb(12, 12, 14));
        let panel = css_color(
            &map,
            &["card_bg_color", "popover_bg_color", "sidebar_bg_color", "view_bg_color", "dialog_bg_color"],
        )
        .unwrap_or_else(|| mix(bg, text, 0.07));
        let accent = css_color(
            &map,
            &["accent_color", "accent_bg_color", "theme_selected_bg_color", "success_color"],
        )
        .unwrap_or_else(|| mix(text, bg, 0.25));
        let accent_text = css_color(&map, &["accent_fg_color", "theme_selected_fg_color"])
            .unwrap_or_else(|| readable_on(accent));
        let dim = css_color(
            &map,
            &["dim_label_color", "insensitive_fg_color", "muted_fg_color", "text_secondary"],
        )
        .unwrap_or_else(|| mix(text, bg, 0.45));
        let border = css_color(&map, &["border_color", "borders", "outline_color"])
            .unwrap_or_else(|| mix(accent, panel, 0.45));
        Some(Noctalia {
            bg,
            panel,
            panel_alt: lift(panel, 14),
            border,
            text,
            dim,
            accent,
            accent_text,
            hover: mix(accent, panel, 0.22),
        })
    }
}
