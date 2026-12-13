use egui::{Align2, Color32, Rect, Response, Rounding, Sense, Stroke, TextureHandle, Ui, Vec2};

use crate::app::App;
use crate::model::{Album, Artist, Playlist};
use crate::theme::{mix, Theme, ThemeKind};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    Prev,
    Play,
    Pause,
    Next,
}

pub struct Card {
    pub id: String,
    pub cover: String,
    pub title: String,
    pub sub: String,
}

impl Card {
    pub fn new(id: impl Into<String>, cover: impl Into<String>, title: impl Into<String>, sub: impl Into<String>) -> Card {
        Card {
            id: id.into(),
            cover: cover.into(),
            title: title.into(),
            sub: sub.into(),
        }
    }

    pub fn album(album: &Album) -> Card {
        Card::new(
            album.id.clone(),
            album.cover_id.clone(),
            album.name.clone(),
            if album.artist.is_empty() { album.genre.clone() } else { album.artist.clone() },
        )
    }

    pub fn artist(artist: &Artist) -> Card {
        Card::new(
            artist.id.clone(),
            artist.cover_id.clone(),
            artist.name.clone(),
            format!("{} albums", artist.album_count),
        )
    }

    pub fn playlist(playlist: &Playlist) -> Card {
        Card::new(
            playlist.id.clone(),
            playlist.cover_id.clone(),
            playlist.name.clone(),
            format!("{} tracks", playlist.song_count),
        )
    }
}

/// Cut text to the card width and mark the cut with three dots.
fn fit_text(ui: &Ui, text: &str, font: &egui::FontId, width: f32) -> String {
    // Cheap check first: a short text never needs a layout pass.
    if text.chars().count() as f32 * font.size * 0.62 <= width {
        return text.to_string();
    }
    let measure = |value: &str| {
        ui.painter()
            .layout_no_wrap(value.to_owned(), font.clone(), Color32::WHITE)
            .size()
            .x
    };
    if measure(text) <= width {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut low = 0usize;
    let mut high = chars.len();
    while low < high {
        let middle = (low + high + 1) / 2;
        let candidate: String = chars[..middle].iter().collect::<String>() + "...";
        if measure(&candidate) <= width {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    let mut out: String = chars[..low].iter().collect();
    out.push_str("...");
    out
}

pub fn initials(label: &str) -> String {
    let mut out = String::new();
    for word in label.split_whitespace().take(2) {
        if let Some(ch) = word.chars().next() {
            out.extend(ch.to_uppercase());
        }
    }
    if out.is_empty() {
        out.push('*');
    }
    out
}

pub fn hash(text: &str) -> u32 {
    let mut value: u32 = 2_166_136_261;
    for byte in text.bytes() {
        value ^= byte as u32;
        value = value.wrapping_mul(16_777_619);
    }
    value
}

pub fn cover_image(
    painter: &egui::Painter,
    rect: Rect,
    theme: &Theme,
    texture: Option<&TextureHandle>,
    seed: &str,
    label: &str,
) {
    match texture {
        Some(tex) if tex.size_vec2().x > 2.0 && tex.size_vec2().y > 2.0 => {
            painter.image(
                tex.id(),
                rect,
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        _ => {
            let seed = hash(seed);
            let base = mix(
                theme.panel_alt,
                theme.accent,
                0.10 + (seed % 48) as f32 / 190.0,
            );
            painter.rect_filled(rect, theme.rounding(), base);

            let angle = (seed % 360) as f32 * std::f32::consts::PI / 180.0;
            let radius = rect.width() * (0.28 + (seed >> 3 & 7) as f32 * 0.03);
            let center = rect.center()
                + Vec2::new(
                    angle.cos() * rect.width() * 0.18,
                    angle.sin() * rect.height() * 0.18,
                );
            painter.circle_filled(center, radius, mix(base, theme.text, 0.10));

            let shift = (seed >> 5 & 15) as f32 / 15.0;
            let line_y = rect.top() + rect.height() * (0.55 + shift * 0.25);
            painter.line_segment(
                [
                    egui::pos2(rect.left(), line_y),
                    egui::pos2(rect.right(), line_y + rect.height() * 0.12),
                ],
                Stroke::new(1.0_f32, mix(base, theme.text, 0.20)),
            );

            if rect.width() >= 48.0 {
                painter.text(
                    rect.left_bottom() + Vec2::new(6.0, -5.0),
                    Align2::LEFT_BOTTOM,
                    initials(label),
                    theme.f((rect.width() * 0.13).clamp(9.0, 30.0)),
                    mix(theme.text, base, 0.35),
                );
            }
        }
    }
    if let Some(stroke) = theme.outline() {
        painter.rect_stroke(rect, theme.card_rounding(), stroke);
    }
}

impl App {
    pub fn card(&mut self, ui: &mut Ui, card: &Card, width: f32) -> Response {
        let theme = self.theme.clone();
        let ctx = ui.ctx().clone();
        let height = width + if theme.is_tui() { 44.0 } else { 50.0 };
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        // Cards above or below the viewport cost nothing: no cover, no text.
        if !ui.is_rect_visible(rect) {
            return response;
        }
        let hovered = response.hovered();

        if hovered {
            if theme.is_tui() {
                ui.painter().rect_stroke(
                    rect.expand(2.0),
                    Rounding::same(0.0),
                    Stroke::new(1.0_f32, theme.accent),
                );
            } else {
                ui.painter().rect_filled(rect.expand(8.0), theme.card_rounding(), theme.hover);
            }
        }

        let art = Rect::from_min_size(rect.min, Vec2::splat(width));
        let texture = self.cover(&ctx, &card.cover, 320);
        cover_image(ui.painter(), art, &theme, texture.as_ref(), &card.id, &card.title);

        let text_pos = rect.min + Vec2::new(0.0, width + if theme.is_tui() { 6.0 } else { 10.0 });
        let painter = ui.painter().with_clip_rect(rect);
        let title_font = theme.f(if theme.is_tui() { 12.5 } else { 13.5 });
        let sub_font = theme.f(if theme.is_tui() { 10.5 } else { 11.0 });
        painter.text(
            text_pos,
            Align2::LEFT_TOP,
            fit_text(ui, &card.title, &title_font, width),
            title_font,
            theme.text,
        );
        painter.text(
            text_pos + Vec2::new(0.0, if theme.is_tui() { 16.0 } else { 19.0 }),
            Align2::LEFT_TOP,
            fit_text(ui, &card.sub, &sub_font, width),
            sub_font,
            theme.dim,
        );

        response
    }

    pub fn transport_button(&mut self, ui: &mut Ui, kind: Transport) -> Response {
        let theme = self.theme.clone();
        let size = if theme.compact { 28.0 } else { 32.0 };
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        let painter = ui.painter();
        let color = if response.hovered() { theme.accent } else { theme.text };
        let center = rect.center();
        let s = size * 0.22;

        match kind {
            Transport::Play => {
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        center + Vec2::new(-s * 0.7, -s),
                        center + Vec2::new(-s * 0.7, s),
                        center + Vec2::new(s * 0.95, 0.0),
                    ],
                    color,
                    Stroke::NONE,
                ));
            }
            Transport::Pause => {
                painter.rect_filled(
                    Rect::from_center_size(center + Vec2::new(-s * 0.45, 0.0), Vec2::new(s * 0.5, s * 1.8)),
                    Rounding::same(1.0),
                    color,
                );
                painter.rect_filled(
                    Rect::from_center_size(center + Vec2::new(s * 0.45, 0.0), Vec2::new(s * 0.5, s * 1.8)),
                    Rounding::same(1.0),
                    color,
                );
            }
            Transport::Next => {
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        center + Vec2::new(-s, -s),
                        center + Vec2::new(-s, s),
                        center + Vec2::new(s * 0.35, 0.0),
                    ],
                    color,
                    Stroke::NONE,
                ));
                painter.rect_filled(
                    Rect::from_center_size(center + Vec2::new(s * 0.9, 0.0), Vec2::new(s * 0.35, s * 2.0)),
                    Rounding::same(1.0),
                    color,
                );
            }
            Transport::Prev => {
                painter.rect_filled(
                    Rect::from_center_size(center + Vec2::new(-s * 0.9, 0.0), Vec2::new(s * 0.35, s * 2.0)),
                    Rounding::same(1.0),
                    color,
                );
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        center + Vec2::new(s, -s),
                        center + Vec2::new(s, s),
                        center + Vec2::new(-s * 0.35, 0.0),
                    ],
                    color,
                    Stroke::NONE,
                ));
            }
        }

        response
    }
}

/// Bracket button of the terminal look.
fn tui_button(ui: &mut Ui, theme: &Theme, label: &str, accent: bool) -> Response {
    let label = theme.name(label);
    let text = format!("[{label}]");
    let font = theme.f(12.0);
    let width = text.chars().count() as f32 * font.size * 0.62 + 10.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let painter = ui.painter();
    let hovered = response.hovered();
    if hovered {
        painter.rect_filled(rect, Rounding::same(0.0), theme.accent);
    }
    let color = if hovered {
        theme.accent_text
    } else if accent {
        theme.accent
    } else {
        theme.dim
    };
    painter.text(rect.center(), Align2::CENTER_CENTER, text, font, color);
    response
}

/// Full width divider with a label inside it, like `-- library ---`.
pub fn terminal_rule_label(ui: &mut Ui, theme: &Theme, text: &str, accent: bool) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 16.0), Sense::hover());
    let y = rect.center().y;
    let painter = ui.painter();
    painter.line_segment(
        [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
        Stroke::new(1.0_f32, theme.border),
    );
    let label = format!(" {} ", theme.name(text));
    let galley = painter.layout_no_wrap(label, theme.f(10.5), theme.accent);
    let size = galley.size();
    let origin = egui::pos2(rect.left(), y - size.y * 0.5);
    painter.rect_filled(
        Rect::from_min_size(origin, size + Vec2::new(4.0, 0.0)),
        Rounding::same(0.0),
        theme.bg,
    );
    painter.galley(origin, galley, if accent { theme.accent } else { theme.dim });
}

pub fn segments(ui: &mut Ui, theme: &Theme, labels: &[&str], selected: usize) -> usize {
    let mut picked = selected;
    if theme.is_tui() {
        ui.horizontal(|ui| {
            for (index, label) in labels.iter().enumerate() {
                let active = index == selected;
                let label = theme.name(label);
                let text = if active {
                    format!("[{label}]")
                } else {
                    format!(" {label} ")
                };
                let width = text.chars().count() as f32 * theme.f(12.0).size * 0.62 + 6.0;
                let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 24.0), Sense::click());
                let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                let color = if active {
                    theme.accent
                } else if response.hovered() {
                    theme.text
                } else {
                    theme.dim
                };
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    text,
                    theme.f(12.0),
                    color,
                );
                if response.clicked() {
                    picked = index;
                }
            }
        });
        return picked;
    }
    ui.horizontal(|ui| {
        for (index, label) in labels.iter().enumerate() {
            let active = index == selected;
            let label = theme.name(label);
            let width = label.chars().count() as f32 * theme.f(12.0).size * 0.62 + 24.0;
            let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::click());
            let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
            let painter = ui.painter();
            let background = if active {
                theme.accent
            } else if response.hovered() {
                theme.hover
            } else {
                theme.panel_alt
            };
            painter.rect_filled(rect, theme.rounding(), background);
            if !active {
                if let Some(stroke) = theme.outline() {
                    painter.rect_stroke(rect, theme.rounding(), stroke);
                }
            }
            let foreground = if active { theme.accent_text } else { theme.dim };
            painter.text(rect.center(), Align2::CENTER_CENTER, label, theme.f(12.0), foreground);
            if response.clicked() {
                picked = index;
            }
        }
    });
    picked
}

fn star_points(center: egui::Pos2, radius: f32) -> Vec<egui::Pos2> {
    (0..10)
        .map(|index| {
            let angle = -std::f32::consts::FRAC_PI_2
                + index as f32 * std::f32::consts::PI / 5.0;
            let length = if index % 2 == 0 { radius } else { radius * 0.45 };
            egui::pos2(
                center.x + angle.cos() * length,
                center.y + angle.sin() * length,
            )
        })
        .collect()
}

/// A star that shows a star or an empty outline. Click it to toggle.
pub struct Star {
    pub filled: bool,
    pub theme: Theme,
}

impl egui::Widget for Star {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        let points = star_points(rect.center(), 7.5);
        if self.filled {
            ui.painter()
                .add(egui::Shape::convex_polygon(points, self.theme.accent, Stroke::NONE));
        } else {
            let color = if response.hovered() {
                self.theme.text
            } else {
                self.theme.dim
            };
            ui.painter()
                .add(egui::Shape::closed_line(points, Stroke::new(1.2_f32, color)));
        }
        response
    }
}

pub fn star_button(ui: &mut Ui, theme: &Theme, filled: bool) -> Response {
    ui.add(Star {
        filled,
        theme: theme.clone(),
    })
}

pub fn accent_button(ui: &mut Ui, theme: &Theme, label: &str) -> Response {
    if theme.is_tui() {
        return tui_button(ui, theme, label, true);
    }
    let label = theme.name(label);
    let width = label.chars().count() as f32 * theme.f(12.0).size * 0.64 + 34.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 30.0), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let painter = ui.painter();
    let background = if response.hovered() {
        mix(theme.accent, Color32::WHITE, 0.16)
    } else {
        theme.accent
    };
    painter.rect_filled(rect, theme.rounding(), background);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        theme.f(12.0),
        theme.accent_text,
    );
    response
}

pub fn ghost_button(ui: &mut Ui, theme: &Theme, label: &str) -> Response {
    if theme.is_tui() {
        return tui_button(ui, theme, label, false);
    }
    let label = theme.name(label);
    let width = label.chars().count() as f32 * theme.f(12.0).size * 0.64 + 28.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 30.0), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(rect, theme.rounding(), theme.hover);
    }
    if let Some(stroke) = theme.outline() {
        painter.rect_stroke(rect, theme.rounding(), stroke);
    }
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        theme.f(12.0),
        if response.hovered() { theme.text } else { theme.dim },
    );
    response
}

pub fn field(
    ui: &mut Ui,
    theme: &Theme,
    label: &str,
    hint: &str,
    value: &mut String,
    password: bool,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let total = ui.available_width();
        let label_width = (total * 0.32).clamp(78.0, 140.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(label_width, 26.0), Sense::hover());
        ui.painter().text(
            rect.left_center(),
            Align2::LEFT_CENTER,
            theme.name(label),
            theme.f(12.0),
            theme.dim,
        );
        let width = (ui.available_width() - 4.0).clamp(80.0, 420.0);
        changed = if theme.is_tui() {
            let (frame_rect, _) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::hover());
            ui.painter()
                .rect_filled(frame_rect, Rounding::same(0.0), theme.panel_alt);
            ui.painter().rect_stroke(
                frame_rect,
                Rounding::same(0.0),
                Stroke::new(1.0_f32, theme.border),
            );
            let inner = frame_rect.shrink2(Vec2::new(5.0, 3.0));
            let response = ui.put(
                inner,
                egui::TextEdit::singleline(value)
                    .frame(false)
                    .hint_text(hint)
                    .font(theme.f(12.0))
                    .text_color(theme.text)
                    .password(password),
            );
            response.changed()
        } else {
            let response = ui.add(
                egui::TextEdit::singleline(value)
                    .hint_text(hint)
                    .desired_width(width)
                    .font(theme.f(12.0))
                    .text_color(theme.text)
                    .password(password),
            );
            response.changed()
        };
    });
    changed
}

pub fn toggle(ui: &mut Ui, theme: &Theme, label: &str, value: &mut bool) -> bool {
    if theme.is_tui() {
        let (rect, response) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), 26.0),
            Sense::click(),
        );
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        let painter = ui.painter();
        let mark = if *value { "[x]" } else { "[ ]" };
        let color = if *value {
            theme.accent
        } else if response.hovered() {
            theme.text
        } else {
            theme.dim
        };
        painter.text(
            rect.left_center(),
            Align2::LEFT_CENTER,
            mark,
            theme.f(12.0),
            color,
        );
        painter.text(
            rect.left_center() + Vec2::new(32.0, 0.0),
            Align2::LEFT_CENTER,
            theme.name(label),
            theme.f(12.0),
            if response.hovered() { theme.text } else { theme.text },
        );
        if response.clicked() {
            *value = !*value;
            return true;
        }
        return false;
    }
    let mut changed = false;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let painter = ui.painter();
    painter.text(
        rect.left_center(),
        Align2::LEFT_CENTER,
        theme.name(label),
        theme.f(12.0),
        theme.text,
    );
    let track = Rect::from_center_size(
        rect.right_center() + Vec2::new(-22.0, 0.0),
        Vec2::new(38.0, 20.0),
    );
    let on = *value;
    painter.rect_filled(track, Rounding::same(10.0), if on { theme.accent } else { theme.panel_alt });
    if !on {
        if let Some(stroke) = theme.outline() {
            painter.rect_stroke(track, Rounding::same(10.0), stroke);
        }
    }
    let knob_x = if on { track.right() - 10.0 } else { track.left() + 10.0 };
    painter.circle_filled(
        egui::pos2(knob_x, track.center().y),
        7.0,
        if on { theme.accent_text } else { theme.dim },
    );
    if response.clicked() {
        *value = !*value;
        changed = true;
    }
    changed
}

fn number_label(value: f32) -> String {
    if (value - value.round()).abs() < 0.05 {
        format!("{:.0}", value)
    } else {
        format!("{:.1}", value)
    }
}

pub fn slider_row(
    ui: &mut Ui,
    theme: &Theme,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
) -> bool {
    let mut changed = false;
    if theme.is_tui() {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(150.0, 26.0), Sense::hover());
            ui.painter().text(
                rect.left_center(),
                Align2::LEFT_CENTER,
                theme.name(label),
                theme.f(12.0),
                theme.dim,
            );
            let width = (ui.available_width() - 84.0).max(90.0);
            let (track, response) =
                ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::click_and_drag());
            let (min, max) = (range.start(), range.end());
            let span = (max - min).max(0.0001);
            let t = ((*value - min) / span).clamp(0.0, 1.0);
            let painter = ui.painter();
            let y = track.center().y;
            let left = track.left() + 2.0;
            let right = track.right() - 2.0;
            painter.line_segment(
                [egui::pos2(left, y), egui::pos2(right, y)],
                Stroke::new(1.0_f32, theme.panel_alt),
            );
            let x = left + (right - left) * t;
            painter.line_segment(
                [egui::pos2(left, y), egui::pos2(x, y)],
                Stroke::new(1.0_f32, theme.accent),
            );
            painter.rect_filled(
                Rect::from_center_size(egui::pos2(x, y), Vec2::splat(7.0)),
                Rounding::same(0.0),
                theme.accent,
            );
            if (response.dragged() || response.clicked()) && response.hovered() {
                if let Some(pos) = response.interact_pointer_pos() {
                    let fraction = ((pos.x - left) / (right - left)).clamp(0.0, 1.0);
                    let mut next = min + fraction * span;
                    next = if span > 20.0 {
                        next.round()
                    } else {
                        (next * 10.0).round() / 10.0
                    };
                    if (next - *value).abs() > 0.0001 {
                        *value = next;
                        changed = true;
                    }
                }
            }
            ui.label(
                egui::RichText::new(format!("{}{}", number_label(*value), suffix))
                    .font(theme.f(11.0))
                    .color(theme.text),
            );
        });
        return changed;
    }
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(150.0, 26.0), Sense::hover());
        ui.painter().text(
            rect.left_center(),
            Align2::LEFT_CENTER,
            theme.name(label),
            theme.f(12.0),
            theme.dim,
        );
        let width = (ui.available_width() - 78.0).max(90.0);
        let response = ui.add_sized(
            [width, 20.0],
            egui::Slider::new(value, range).show_value(false).text(""),
        );
        ui.label(
            egui::RichText::new(format!("{}{}", number_label(*value), suffix))
                .font(theme.f(11.0))
                .color(theme.text),
        );
        changed = response.changed();
    });
    changed
}

pub fn section_frame(ui: &mut Ui, theme: &Theme, title: &str, body: impl FnOnce(&mut Ui)) {
    ui.add_space(8.0);
    if theme.is_tui() {
        terminal_rule_label(ui, theme, title, true);
        ui.add_space(8.0);
        let top = ui.cursor().min.y;
        let gutter = ui.cursor().min.x + 6.0;
        ui.indent(("tui_section", title), |ui| {
            let width = (ui.available_width() - 2.0).max(80.0);
            ui.set_max_width(width);
            body(ui);
        });
        let bottom = ui.cursor().min.y - 4.0;
        if bottom > top + 4.0 {
            ui.painter().line_segment(
                [egui::pos2(gutter, top), egui::pos2(gutter, bottom)],
                Stroke::new(1.0_f32, theme.border),
            );
        }
        ui.add_space(6.0);
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 8.0), Sense::hover());
        let y = rect.center().y;
        ui.painter().line_segment(
            [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
            Stroke::new(1.0_f32, theme.border),
        );
        return;
    }
    let mut frame = egui::Frame::none()
        .fill(theme.panel)
        .inner_margin(egui::Margin::symmetric(18.0, 16.0))
        .rounding(egui::Rounding::same((theme.radius + 3.0).clamp(10.0, 20.0)));
    if let Some(stroke) = theme.outline() {
        frame = frame.stroke(stroke);
    }
    if let Some(shadow) = theme.shadow() {
        frame = frame.shadow(shadow);
    }
    frame.show(ui, |ui| {
        let width = (ui.available_width() - 2.0).max(80.0);
        ui.set_max_width(width);
        ui.label(
            egui::RichText::new(theme.name(title).to_uppercase())
                .font(theme.f(9.5))
                .color(theme.dim),
        );
        ui.add_space(12.0);
        body(ui);
    });
}

pub fn progress_bar(ui: &mut Ui, theme: &Theme, fraction: f32, width: f32, interactive: bool) -> Option<f32> {
    let sense = if interactive {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let height = if theme.compact { 14.0 } else { 18.0 };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), sense);
    let fraction = fraction.clamp(0.0, 1.0);

    let mut seek = None;
    if interactive && (response.dragged() || response.clicked()) {
        if let Some(pos) = response.interact_pointer_pos() {
            seek = Some(((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0));
        }
    }

    let painter = ui.painter();
    let thickness = if theme.kind == ThemeKind::Tui { 2.0 } else { 4.0 };
    let track = Rect::from_center_size(rect.center(), Vec2::new(rect.width(), thickness));
    painter.rect_filled(track, Rounding::same(2.0), theme.panel_alt);
    painter.rect_filled(
        Rect::from_min_size(track.min, Vec2::new(track.width() * fraction, thickness)),
        Rounding::same(2.0),
        theme.accent,
    );
    if response.hovered() || response.dragged() {
        painter.circle_filled(
            egui::pos2(track.left() + track.width() * fraction, track.center().y),
            5.0,
            theme.accent,
        );
    }
    seek
}
