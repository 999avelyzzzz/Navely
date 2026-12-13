use std::collections::HashMap;

use egui::{Align2, Rect, RichText, Sense, Stroke, Ui, Vec2};

use crate::app::{dur_fmt, long_dur, AlbumsKind, App, View};
use crate::config::{self, Config, HistoryEntry};
use crate::model::StarKind;
use crate::theme::{mix, TextCase, Theme, ThemeKind, ACCENTS};
use crate::widgets::{self, Card};

#[derive(Clone)]
enum Click {
    Album(String),
    Artist(String),
    Playlist(String),
    /// An artist the library does not hold: search for the name instead.
    SearchArtist(String),
}

struct YearStats {
    plays: usize,
    minutes: u64,
    artists: Vec<(String, usize)>,
    albums: Vec<(String, usize)>,
    songs: Vec<(String, String, usize)>,
    genres: Vec<(String, usize)>,
    months: [usize; 12],
}

impl App {
    pub fn view_current(&mut self, ui: &mut Ui) {
        match self.view.clone() {
            View::Home => self.view_home(ui),
            View::Year => self.view_year(ui),
            View::Favorites => self.view_favorites(ui),
            View::Playlists => self.view_playlists(ui),
            View::Albums => self.view_albums(ui),
            View::Artists => self.view_artists(ui),
            View::Recents => self.view_recents(ui),
            View::Search => self.view_search(ui),
            View::Settings => self.view_settings(ui),
            View::Album(id) => self.view_album(ui, &id),
            View::Artist(id) => self.view_artist(ui, &id),
            View::Playlist(id) => self.view_playlist(ui, &id),
        }
    }

    // ---------------- shared pieces ----------------

    fn page_title(&self, ui: &mut Ui, title: &str, sub: &str) {
        let theme = &self.theme;
        let title = theme.name(title);
        if theme.is_tui() {
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(">").font(theme.f(22.0)).color(theme.accent));
                ui.label(RichText::new(title).font(theme.f(22.0)).color(theme.text));
            });
            if !sub.is_empty() {
                ui.label(
                    RichText::new(format!("  · {}", theme.name(sub)))
                        .font(theme.f(11.0))
                        .color(theme.dim),
                );
            }
            let width = ui.available_width();
            let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 10.0), Sense::hover());
            let y = rect.center().y;
            ui.painter().line_segment(
                [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
                Stroke::new(1.0_f32, theme.border),
            );
            ui.add_space(12.0);
            return;
        }
        ui.add_space(10.0);
        ui.label(RichText::new(title).font(theme.f(32.0)).color(theme.text));
        if !sub.is_empty() {
            ui.label(RichText::new(theme.name(sub)).font(theme.f(12.0)).color(theme.dim));
        }
        ui.add_space(20.0);
    }

    fn row_header(&mut self, ui: &mut Ui, title: &str, action: Option<(&str, View)>) {
        let theme = self.theme.clone();
        let label = theme.name(title);
        if theme.is_tui() {
            ui.horizontal(|ui| {
                widgets::terminal_rule_label(ui, &theme, title, true);
                if let Some((text, view)) = action {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::ghost_button(ui, &theme, text).clicked() {
                            self.open(view);
                        }
                    });
                }
            });
            ui.add_space(8.0);
            return;
        }
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(label.to_uppercase())
                    .font(theme.f(10.0))
                    .color(theme.dim),
            );
            if let Some((text, view)) = action {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::ghost_button(ui, &theme, text).clicked() {
                        self.open(view);
                    }
                });
            }
        });
        ui.add_space(6.0);
    }

    fn apply_click(&mut self, click: Click) {
        match click {
            Click::Album(id) => self.open(View::Album(id)),
            Click::Artist(id) => self.open(View::Artist(id)),
            Click::Playlist(id) => self.open(View::Playlist(id)),
            Click::SearchArtist(name) => {
                self.search = name;
                self.search_tab = 2;
                self.open(View::Search);
                self.run_search();
            }
        }
    }

    fn grid(&mut self, ui: &mut Ui, items: Vec<(Card, Click)>) -> Option<Click> {
        let theme = self.theme.clone();
        let width = if theme.compact { 122.0 } else { 146.0 };
        let mut picked = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = if theme.is_tui() { 16.0 } else { 14.0 };
            for (card, click) in items {
                if self.card(ui, &card, width).clicked() {
                    picked = Some(click.clone());
                }
            }
        });
        picked
    }

    fn row(&mut self, ui: &mut Ui, id: &str, items: Vec<(Card, Click)>) -> Option<Click> {
        let theme = self.theme.clone();
        let width = if theme.compact { 116.0 } else { 138.0 };
        let mut picked = None;
        ui.push_id(id, |ui| {
            egui::ScrollArea::horizontal()
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for (card, click) in items {
                            if self.card(ui, &card, width).clicked() {
                                picked = Some(click.clone());
                            }
                        }
                    });
                });
        });
        picked
    }

    fn songs_table(&mut self, ui: &mut Ui, songs: &[crate::model::Song], show_album: bool) {
        let theme = self.theme.clone();
        if songs.is_empty() {
            ui.label(RichText::new(theme.name("no tracks here")).font(theme.f(12.0)).color(theme.dim));
            return;
        }
        let thumb = if theme.compact { 22.0 } else { 26.0 };
        let row_height = thumb + if theme.compact { 6.0 } else { 10.0 };
        let ctx = ui.ctx().clone();
        for (index, song) in songs.iter().enumerate() {
            let (rect, response) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), row_height), Sense::click());
            let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
            // Rows outside the viewport cost nothing: no cover, no text.
            if !ui.is_rect_visible(rect) {
                continue;
            }
            let texture = self.cover(&ctx, &song.cover_id, 96);
            let painter = ui.painter();
            let hovered = response.hovered();
            if hovered {
                painter.rect_filled(rect, theme.rounding(), theme.hover);
            }
            let faint = if hovered { theme.text } else { theme.dim };
            let art = Rect::from_center_size(
                rect.left_center() + Vec2::new(8.0 + thumb * 0.5, 0.0),
                Vec2::splat(thumb),
            );
            widgets::cover_image(painter, art, &theme, texture.as_ref(), &song.id, &song.title);
            painter.text(
                rect.left_center() + Vec2::new(8.0 + thumb + 12.0, 0.0),
                Align2::LEFT_CENTER,
                format!("{:02}", index + 1),
                theme.f(10.5),
                faint,
            );
            painter.text(
                rect.left_center() + Vec2::new(8.0 + thumb + 34.0, 0.0),
                Align2::LEFT_CENTER,
                &song.title,
                theme.f(12.5),
                theme.text,
            );
            let sub = if show_album {
                format!("{} · {}", song.artist, song.album)
            } else {
                song.artist.clone()
            };
            painter.text(
                rect.right_center() - Vec2::new(84.0, 0.0),
                Align2::RIGHT_CENTER,
                sub,
                theme.f(10.5),
                faint,
            );
            painter.text(
                rect.right_center() - Vec2::new(40.0, 0.0),
                Align2::RIGHT_CENTER,
                dur_fmt(song.duration as f32),
                theme.f(10.5),
                faint,
            );
            let star_rect = Rect::from_center_size(
                rect.right_center() - Vec2::new(16.0, 0.0),
                Vec2::splat(22.0),
            );
            let filled = self.is_starred(&song.id, StarKind::Song);
            let star = ui.put(
                star_rect,
                widgets::Star {
                    filled,
                    theme: theme.clone(),
                },
            );
            if star.clicked() {
                self.toggle_star(&song.id, StarKind::Song);
            } else if response.clicked() {
                self.play_queue(songs.to_vec(), index);
            }
            if response.secondary_clicked() {
                self.queue.push(song.clone());
                self.set_toast(format!("added {} to the queue", song.title));
            }
        }
    }

    fn empty_state(&self, ui: &mut Ui, title: &str, hint: &str) {
        let theme = &self.theme;
        ui.add_space(18.0);
        ui.label(RichText::new(theme.name(title)).font(theme.f(16.0)).color(theme.text));
        ui.label(RichText::new(theme.name(hint)).font(theme.f(12.0)).color(theme.dim));
        ui.add_space(18.0);
    }

    fn loading_or_empty(&self, ui: &mut Ui, loading: bool, title: &str) {
        if loading {
            ui.add_space(18.0);
            ui.label(RichText::new(self.theme.name("loading…")).font(self.theme.f(12.0)).color(self.theme.dim));
        } else {
            self.empty_state(
                ui,
                title,
                "check the server address in settings and hit refresh",
            );
        }
    }

    fn back(&mut self, ui: &mut Ui, view: View) {
        let theme = self.theme.clone();
        if widgets::ghost_button(ui, &theme, "< back").clicked() {
            self.open(view);
        }
        ui.add_space(8.0);
    }

    // ---------------- home ----------------

    fn view_home(&mut self, ui: &mut Ui) {
        self.page_title(ui, "home", "your own library, nothing else");
        self.hero(ui);
        ui.add_space(18.0);

        let newest = self.albums.get(&AlbumsKind::Newest).cloned().unwrap_or_default();
        let newest: Vec<(Card, Click)> = newest
            .iter()
            .map(|a| (Card::album(a), Click::Album(a.id.clone())))
            .collect();
        if !newest.is_empty() {
            self.row_header(ui, "recently added", Some(("all albums", View::Albums)));
            if let Some(click) = self.row(ui, "home-new", newest) {
                self.apply_click(click);
            }
            ui.add_space(16.0);
        }

        let playlists: Vec<(Card, Click)> = self
            .playlists
            .clone()
            .unwrap_or_default()
            .into_iter()
            .map(|p| (Card::playlist(&p), Click::Playlist(p.id)))
            .collect();
        if !playlists.is_empty() {
            self.row_header(ui, "playlists", Some(("all playlists", View::Playlists)));
            if let Some(click) = self.row(ui, "home-playlists", playlists) {
                self.apply_click(click);
            }
            ui.add_space(16.0);
        }

        let artists: Vec<(Card, Click)> = self
            .artists
            .clone()
            .unwrap_or_default()
            .into_iter()
            .take(14)
            .map(|a| (Card::artist(&a), Click::Artist(a.id)))
            .collect();
        if !artists.is_empty() {
            self.row_header(ui, "artists", Some(("all artists", View::Artists)));
            if let Some(click) = self.row(ui, "home-artists", artists) {
                self.apply_click(click);
            }
            ui.add_space(16.0);
        }

        if self.random_songs.is_empty() {
            self.load_random_songs_public();
        }
        if !self.random_songs.is_empty() {
            self.row_header(ui, "made for you", None);
            let songs = self.random_songs.clone();
            self.songs_table(ui, &songs, false);
        }
    }

    fn hero(&mut self, ui: &mut Ui) {
        let theme = self.theme.clone();
        let height = if theme.compact { 112.0 } else { 146.0 };
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(rect, theme.rounding(), mix(theme.panel_alt, theme.accent, 0.13));
        if let Some(stroke) = theme.outline() {
            painter.rect_stroke(rect, theme.rounding(), stroke);
        }

        let hour = (config::now_ts().rem_euclid(86_400) / 3_600) as u32;
        let greeting = match hour {
            5..=11 => "good morning",
            12..=17 => "good afternoon",
            18..=22 => "good evening",
            _ => "late night",
        };
        let title = if theme.kind == ThemeKind::Tui {
            theme.name(&format!("{greeting}, nav"))
        } else {
            theme.name(&format!("{greeting}, nav."))
        };
        let title_font = theme.f(if theme.kind == ThemeKind::Tui { 22.0 } else { 26.0 });
        let indent = if theme.is_tui() {
            painter.text(
                rect.left_top() + Vec2::new(24.0, 20.0),
                Align2::LEFT_TOP,
                ">",
                title_font.clone(),
                theme.accent,
            );
            title_font.size * 0.85
        } else {
            0.0
        };
        painter.text(
            rect.left_top() + Vec2::new(24.0 + indent, 20.0),
            Align2::LEFT_TOP,
            title,
            title_font,
            theme.text,
        );
        painter.text(
            rect.left_top() + Vec2::new(24.0 + indent, 52.0),
            Align2::LEFT_TOP,
            format!("{} · {} albums · {} tracks in queue", self.server_label(), self.albums.get(&AlbumsKind::Newest).map(|a| a.len()).unwrap_or(0), self.queue.len()),
            theme.f(11.5),
            theme.dim,
        );

        let label = theme.name("play random");
        let label = if theme.is_tui() {
            format!("[{label}]")
        } else {
            label
        };
        let width = label.chars().count() as f32 * theme.f(11.0).size * 0.68 + 30.0;
        let button = Rect::from_min_size(
            rect.left_bottom() + Vec2::new(24.0, -46.0),
            Vec2::new(width, 28.0),
        );
        let response = ui.interact(button, ui.id().with("hero_random"), Sense::click());
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        let hovered = response.hovered();
        let color = if theme.is_tui() {
            if hovered {
                painter.rect_filled(button, theme.rounding(), theme.accent);
                theme.accent_text
            } else {
                theme.accent
            }
        } else {
            let fill = if hovered {
                mix(theme.accent, egui::Color32::WHITE, 0.15)
            } else {
                theme.accent
            };
            painter.rect_filled(button, theme.rounding(), fill);
            theme.accent_text
        };
        painter.text(button.center(), Align2::CENTER_CENTER, label, theme.f(11.0), color);
        if response.clicked() {
            if self.random_songs.is_empty() {
                self.load_random_songs_public();
                self.set_toast("building a random mix…");
            } else {
                let list = self.random_songs.clone();
                self.play_queue(list, 0);
            }
        }
    }

    // ---------------- your year ----------------

    fn view_year(&mut self, ui: &mut Ui) {
        let theme = self.theme.clone();
        self.page_title(ui, "your year", "what you played, in numbers");

        let mut years: Vec<i32> = self.history.iter().map(|e| config::year_of(e.ts)).collect();
        years.push(config::ymd(config::now_ts()).0);
        years.sort_unstable();
        years.dedup();
        years.reverse();
        if !years.contains(&self.year) {
            self.year = years[0];
        }
        let labels: Vec<String> = years.iter().map(|y| y.to_string()).collect();
        let refs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
        let selected = years.iter().position(|y| *y == self.year).unwrap_or(0);
        let picked = widgets::segments(ui, &theme, &refs, selected);
        self.year = years[picked];
        ui.add_space(16.0);

        let stats = year_stats(&self.history, self.year);
        if stats.plays == 0 {
            self.empty_state(
                ui,
                &format!("no listening data for {}", self.year),
                "play something and it will show up here",
            );
            let lifetime = year_stats(&self.history, i32::MIN);
            ui.label(
                RichText::new(theme.name("all time"))
                    .font(theme.f(11.0))
                    .color(theme.accent),
            );
            stat_grid(
                ui,
                &theme,
                &[
                    ("minutes", long_dur(lifetime.minutes), "listened"),
                    ("plays", lifetime.plays.to_string(), "tracks started"),
                    ("artists", lifetime.artists.len().to_string(), "different"),
                    ("genres", lifetime.genres.len().to_string(), "different"),
                ],
            );
            return;
        }

        stat_grid(
            ui,
            &theme,
            &[
                ("minutes", long_dur(stats.minutes), "listened"),
                ("plays", stats.plays.to_string(), "tracks started"),
                ("artists", stats.artists.len().to_string(), "different"),
                ("genres", stats.genres.len().to_string(), "different"),
            ],
        );

        ui.add_space(18.0);
        self.row_header(ui, "top artists", None);
        let mut cards: Vec<Card> = Vec::new();
        for (name, _) in stats.artists.iter().take(10) {
            let cover = self
                .history
                .iter()
                .find(|e| &e.artist == name && !e.cover.is_empty())
                .map(|e| e.cover.clone())
                .unwrap_or_default();
            cards.push(Card::new(
                format!("year-artist-{name}"),
                cover,
                name.clone(),
                "top artist",
            ));
        }
        let width = if theme.compact { 116.0 } else { 138.0 };
        ui.horizontal_wrapped(|ui| {
            for card in cards {
                self.card(ui, &card, width);
            }
        });

        ui.add_space(18.0);
        self.row_header(ui, "most played songs", None);
        rank_list(
            ui,
            &theme,
            stats
                .songs
                .iter()
                .take(10)
                .map(|(title, artist, count)| (title.clone(), format!("{artist} · {count}x")))
                .collect(),
        );

        ui.add_space(14.0);
        self.row_header(ui, "top albums", None);
        rank_list(
            ui,
            &theme,
            stats
                .albums
                .iter()
                .take(10)
                .map(|(album, count)| (album.clone(), format!("{count} plays")))
                .collect(),
        );

        ui.add_space(18.0);
        self.row_header(ui, "by month", None);
        month_bars(ui, &theme, &stats.months);
    }

    // ---------------- playlists ----------------

    fn view_playlists(&mut self, ui: &mut Ui) {
        self.page_title(ui, "playlists", "collections from your server");
        let Some(list) = self.playlists.clone() else {
            self.loading_or_empty(ui, self.loading_playlists, "no playlists");
            return;
        };
        if list.is_empty() {
            self.empty_state(ui, "no playlists yet", "create them in Navidrome, they appear here");
            return;
        }
        let items: Vec<(Card, Click)> = list
            .iter()
            .map(|p| (Card::playlist(p), Click::Playlist(p.id.clone())))
            .collect();
        if let Some(click) = self.grid(ui, items) {
            self.apply_click(click);
        }
    }

    fn view_playlist(&mut self, ui: &mut Ui, id: &str) {
        self.back(ui, View::Playlists);
        // The list is moved out, not cloned, and put back before the frame ends.
        let Some((name, songs)) = self.playlist_detail.take() else {
            self.loading_or_empty(ui, self.loading_playlist, "playlist not found");
            return;
        };
        let cover = songs.first().map(|s| s.cover_id.clone()).unwrap_or_default();
        self.detail_header(
            ui,
            &name,
            &format!(
                "{} tracks · {}",
                songs.len(),
                long_dur((songs.iter().map(|s| s.duration as u64).sum::<u64>()) / 60)
            ),
            &cover,
            &id,
            &songs,
            None,
        );
        self.songs_table(ui, &songs, true);
        self.playlist_detail = Some((name, songs));
    }

    // ---------------- albums ----------------

    fn view_albums(&mut self, ui: &mut Ui) {
        let theme = self.theme.clone();
        self.page_title(ui, "albums", "everything on the server");
        let kinds = [
            (AlbumsKind::Alphabetical, "A-Z"),
            (AlbumsKind::Newest, "newest"),
            (AlbumsKind::Recent, "recent"),
            (AlbumsKind::Frequent, "most played"),
        ];
        let labels: Vec<&str> = kinds.iter().map(|(_, label)| *label).collect();
        let selected = if self.album_sort < kinds.len() {
            self.album_sort
        } else {
            0
        };
        let picked = widgets::segments(ui, &theme, &labels, selected);
        if picked != selected {
            self.album_sort = picked;
            self.load_albums(kinds[picked].0, false);
        }
        ui.add_space(14.0);

        let kind = kinds[self.album_sort].0;
        let Some(list) = self.albums.get(&kind).cloned() else {
            self.loading_or_empty(ui, self.loading_albums.contains(&kind), "no albums");
            return;
        };
        if list.is_empty() {
            self.loading_or_empty(ui, self.loading_albums.contains(&kind), "no albums");
            return;
        }
        let items: Vec<(Card, Click)> = list
            .iter()
            .map(|a| (Card::album(a), Click::Album(a.id.clone())))
            .collect();
        if let Some(click) = self.grid(ui, items) {
            self.apply_click(click);
        }
        ui.add_space(16.0);
        if !self.is_demo() {
            if widgets::ghost_button(ui, &theme, "load more").clicked() {
                self.load_albums(kind, true);
            }
        }
    }

    fn view_album(&mut self, ui: &mut Ui, id: &str) {
        self.back(ui, View::Albums);
        let Some((album, songs)) = self.album_detail.take() else {
            self.loading_or_empty(ui, self.loading_album, "album not found");
            return;
        };
        self.detail_header(
            ui,
            &album.name,
            &format!(
                "{} · {} · {} tracks · {}",
                album.artist,
                album.year,
                album.song_count.max(songs.len() as u32),
                long_dur((songs.iter().map(|s| s.duration as u64).sum::<u64>()) / 60)
            ),
            &album.cover_id,
            id,
            &songs,
            Some(StarKind::Album),
        );
        self.songs_table(ui, &songs, false);
        self.album_detail = Some((album, songs));
    }

    fn detail_header(
        &mut self,
        ui: &mut Ui,
        title: &str,
        sub: &str,
        cover: &str,
        seed: &str,
        songs: &[crate::model::Song],
        star: Option<StarKind>,
    ) {
        let theme = self.theme.clone();
        let ctx = ui.ctx().clone();
        ui.horizontal(|ui| {
            let size = if theme.compact { 112.0 } else { 148.0 };
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
            let texture = self.cover(&ctx, cover, 320);
            widgets::cover_image(ui.painter(), rect, &theme, texture.as_ref(), seed, title);
            ui.add_space(16.0);
            ui.vertical(|ui| {
                ui.add_space(4.0);
                let shown = if theme.is_tui() {
                    format!("> {title}")
                } else {
                    title.to_string()
                };
                ui.label(RichText::new(shown).font(theme.f(24.0)).color(theme.text));
                ui.label(RichText::new(sub).font(theme.f(11.5)).color(theme.dim));
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if widgets::accent_button(ui, &theme, "PLAY").clicked() {
                        self.play_queue(songs.to_vec(), 0);
                    }
                    if widgets::ghost_button(ui, &theme, "queue all").clicked() {
                        for song in songs {
                            self.queue.push(song.clone());
                        }
                        self.set_toast("album added to the queue");
                    }
                    if widgets::ghost_button(ui, &theme, "shuffle").clicked() {
                        let mut list = songs.to_vec();
                        let step = (config::now_ts() as usize) % list.len().max(1);
                        list.rotate_left(step);
                        self.play_queue(list, 0);
                    }
                    if let Some(kind) = star {
                        ui.add_space(8.0);
                        let filled = self.is_starred(seed, kind);
                        if widgets::star_button(ui, &theme, filled).clicked() {
                            self.toggle_star(seed, kind);
                        }
                    }
                });
            });
        });
        ui.add_space(16.0);
    }

    // ---------------- artists ----------------

    fn view_artists(&mut self, ui: &mut Ui) {
        self.page_title(ui, "artists", "who lives in your library");
        let Some(list) = self.artists.clone() else {
            self.loading_or_empty(ui, self.loading_artists, "no artists");
            return;
        };
        if list.is_empty() {
            self.loading_or_empty(ui, self.loading_artists, "no artists");
            return;
        }
        let items: Vec<(Card, Click)> = list
            .iter()
            .map(|a| (Card::artist(a), Click::Artist(a.id.clone())))
            .collect();
        if let Some(click) = self.grid(ui, items) {
            self.apply_click(click);
        }
    }

    fn view_artist(&mut self, ui: &mut Ui, _id: &str) {
        self.back(ui, View::Artists);
        let Some((artist, mut albums, songs)) = self.artist_detail.take() else {
            self.loading_or_empty(ui, self.loading_artist, "artist not found");
            return;
        };
        let theme = self.theme.clone();
        let ctx = ui.ctx().clone();
        albums.sort_by(|a, b| b.year.cmp(&a.year).then_with(|| a.name.cmp(&b.name)));

        let cover = albums
            .iter()
            .map(|a| a.cover_id.clone())
            .find(|id| !id.is_empty())
            .unwrap_or_else(|| artist.cover_id.clone());

        let tracks: u64 = albums.iter().map(|a| a.song_count as u64).sum();
        let shown_tracks = if tracks == 0 { songs.len() as u64 } else { tracks };
        let seconds: u64 = albums.iter().map(|a| a.duration as u64).sum();
        let mut low = u32::MAX;
        let mut high = 0;
        for year in albums.iter().map(|a| a.year).filter(|y| *y > 0) {
            low = low.min(year);
            high = high.max(year);
        }
        let span = match (low == u32::MAX, low == high) {
            (true, _) => String::new(),
            (false, true) => format!("{low}"),
            (false, false) => format!("{low}–{high}"),
        };
        let mut genres: Vec<(String, usize)> = Vec::new();
        for album in &albums {
            if album.genre.is_empty() {
                continue;
            }
            match genres
                .iter_mut()
                .find(|(name, _)| name.eq_ignore_ascii_case(&album.genre))
            {
                Some((_, count)) => *count += 1,
                None => genres.push((album.genre.clone(), 1)),
            }
        }
        genres.sort_by(|a, b| b.1.cmp(&a.1));
        let genre = genres.first().map(|(name, _)| name.clone()).unwrap_or_default();

        let mut facts = format!(
            "{} albums · {} tracks",
            albums.len(),
            shown_tracks
        );
        if seconds > 0 {
            facts.push_str(&format!(" · {}", long_dur(seconds)));
        } else if !songs.is_empty() {
            facts.push_str(&format!(
                " · {}",
                long_dur(songs.iter().map(|s| s.duration as u64).sum())
            ));
        }

        // Hero: big art, the name, a facts line and the play buttons.
        let mut frame = egui::Frame::none()
            .fill(theme.panel)
            .inner_margin(egui::Margin::symmetric(20.0, 18.0))
            .rounding(egui::Rounding::same((theme.radius + 4.0).clamp(10.0, 22.0)));
        if let Some(stroke) = theme.outline() {
            frame = frame.stroke(stroke);
        }
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let size = if theme.compact { 116.0 } else { 168.0 };
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
                let texture = self.cover(&ctx, &cover, 640);
                widgets::cover_image(
                    ui.painter(),
                    rect,
                    &theme,
                    texture.as_ref(),
                    &artist.id,
                    &artist.name,
                );
                ui.add_space(20.0);
                ui.vertical(|ui| {
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(theme.name("artist"))
                                .font(theme.f(10.5))
                                .color(theme.accent),
                        );
                        if !span.is_empty() {
                            ui.label(
                                RichText::new(format!("· {span}"))
                                    .font(theme.f(10.5))
                                    .color(theme.dim),
                            );
                        }
                        if !genre.is_empty() {
                            ui.label(
                                RichText::new(format!("· {}", theme.name(&genre)))
                                    .font(theme.f(10.5))
                                    .color(theme.dim),
                            );
                        }
                    });
                    ui.add_space(2.0);
                    let title = if theme.is_tui() {
                        format!("> {}", artist.name)
                    } else {
                        artist.name.clone()
                    };
                    let size = if theme.compact { 26.0 } else { 34.0 };
                    ui.label(RichText::new(title).font(theme.f(size)).color(theme.text));
                    ui.label(
                        RichText::new(theme.name(&facts))
                            .font(theme.f(11.5))
                            .color(theme.dim),
                    );
                    ui.add_space(14.0);
                    ui.horizontal_wrapped(|ui| {
                        if widgets::accent_button(ui, &theme, "PLAY TOP TRACKS").clicked()
                            && !songs.is_empty()
                        {
                            self.play_queue(songs.to_vec(), 0);
                        }
                        if widgets::ghost_button(ui, &theme, "shuffle").clicked()
                            && !songs.is_empty()
                        {
                            let mut list = songs.to_vec();
                            let step = (config::now_ts() as usize) % list.len().max(1);
                            list.rotate_left(step);
                            self.play_queue(list, 0);
                        }
                        if widgets::ghost_button(ui, &theme, "queue top").clicked()
                            && !songs.is_empty()
                        {
                            for song in &songs {
                                self.queue.push(song.clone());
                            }
                            self.set_toast("top tracks added to the queue");
                        }
                        ui.add_space(8.0);
                        let filled = self.is_starred(&artist.id, StarKind::Artist);
                        if widgets::star_button(ui, &theme, filled).clicked() {
                            self.toggle_star(&artist.id, StarKind::Artist);
                        }
                    });
                });
            });
        });
        ui.add_space(18.0);

        if !songs.is_empty() {
            self.row_header(ui, "top songs", None);
            self.songs_table(ui, &songs, true);
            ui.add_space(16.0);
        }
        if !albums.is_empty() {
            self.row_header(ui, "albums", None);
            let items: Vec<(Card, Click)> = albums
                .iter()
                .map(|a| {
                    let count = if a.song_count == 1 {
                        "1 track".to_string()
                    } else {
                        format!("{} tracks", a.song_count)
                    };
                    let sub = if a.year > 0 {
                        format!("{} · {count}", a.year)
                    } else {
                        count
                    };
                    (
                        Card::new(a.id.clone(), a.cover_id.clone(), a.name.clone(), sub),
                        Click::Album(a.id.clone()),
                    )
                })
                .collect();
            if let Some(click) = self.grid(ui, items) {
                self.apply_click(click);
            }
            ui.add_space(16.0);
        }

        let info = self.artist_info.clone();
        if let Some(info) = &info {
            let text = info.biography.replace('\n', " ");
            let text = text.trim();
            if !text.is_empty() {
                let theme = self.theme.clone();
                self.row_header(ui, "about", None);
                let limit = 560usize;
                let chars: Vec<char> = text.chars().collect();
                let open = self.show_bio || chars.len() <= limit;
                let body: String = if open {
                    text.to_string()
                } else {
                    let head: String = chars[..limit].iter().collect();
                    match head.rfind(' ') {
                        Some(index) => format!("{}…", &head[..index]),
                        None => format!("{head}…"),
                    }
                };
                ui.label(RichText::new(body).font(theme.f(12.0)).color(theme.text));
                if chars.len() > limit {
                    let label = if self.show_bio { "less" } else { "more" };
                    ui.add_space(4.0);
                    if widgets::ghost_button(ui, &theme, label).clicked() {
                        self.show_bio = !self.show_bio;
                    }
                }
                ui.add_space(16.0);
            }
            if !info.similar.is_empty() {
                self.row_header(ui, "sounds like", None);
                let known: Vec<String> = self
                    .artists
                    .as_ref()
                    .map(|list| list.iter().map(|a| a.id.clone()).collect())
                    .unwrap_or_default();
                let items: Vec<(Card, Click)> = info
                    .similar
                    .iter()
                    .map(|a| {
                        let click = if known.iter().any(|id| id == &a.id) {
                            Click::Artist(a.id.clone())
                        } else {
                            Click::SearchArtist(a.name.clone())
                        };
                        (Card::artist(a), click)
                    })
                    .collect();
                if let Some(click) = self.grid(ui, items) {
                    self.apply_click(click);
                }
            }
        }

        self.artist_detail = Some((artist, albums, songs));
    }

    // ---------------- favorites ----------------

    fn view_favorites(&mut self, ui: &mut Ui) {
        self.page_title(ui, "favorites", "the stars you put on tracks, albums and artists");
        let Some(starred) = self.star.clone() else {
            self.loading_or_empty(ui, self.loading_star, "nothing starred yet");
            return;
        };
        if starred.songs.is_empty() && starred.albums.is_empty() && starred.artists.is_empty() {
            self.empty_state(
                ui,
                "nothing starred yet",
                "press the star on a track, an album or an artist and it lands here",
            );
            return;
        }
        if !starred.albums.is_empty() {
            self.row_header(ui, "albums", None);
            let items: Vec<(Card, Click)> = starred
                .albums
                .iter()
                .map(|a| (Card::album(a), Click::Album(a.id.clone())))
                .collect();
            if let Some(click) = self.grid(ui, items) {
                self.apply_click(click);
            }
            ui.add_space(16.0);
        }
        if !starred.artists.is_empty() {
            self.row_header(ui, "artists", None);
            let items: Vec<(Card, Click)> = starred
                .artists
                .iter()
                .map(|a| (Card::artist(a), Click::Artist(a.id.clone())))
                .collect();
            if let Some(click) = self.grid(ui, items) {
                self.apply_click(click);
            }
            ui.add_space(16.0);
        }
        if !starred.songs.is_empty() {
            self.row_header(ui, "songs", None);
            self.songs_table(ui, &starred.songs, true);
        }
    }

    // ---------------- recents ----------------

    fn view_recents(&mut self, ui: &mut Ui) {
        let theme = self.theme.clone();
        self.page_title(ui, "recents", "what you and your server touched last");

        let history = self.history.clone();
        if !history.is_empty() {
            self.row_header(ui, "played by you", Some(("your year", View::Year)));
            let rows = history.len().min(30);
            let ctx = ui.ctx().clone();
            for entry in history.iter().take(rows) {
                let (rect, response) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::click());
                let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                let texture = self.cover(&ctx, &entry.cover, 96);
                let painter = ui.painter();
                if response.hovered() {
                    painter.rect_filled(rect, theme.rounding(), theme.hover);
                }
                let art = Rect::from_center_size(
                    rect.left_center() + Vec2::new(18.0, 0.0),
                    Vec2::splat(26.0),
                );
                widgets::cover_image(painter, art, &theme, texture.as_ref(), &entry.id, &entry.title);
                painter.text(
                    rect.left_center() + Vec2::new(40.0, 0.0),
                    Align2::LEFT_CENTER,
                    &entry.title,
                    theme.f(12.5),
                    theme.text,
                );
                painter.text(
                    rect.left_center() + Vec2::new(rect.width() * 0.45, 0.0),
                    Align2::LEFT_CENTER,
                    format!("{} · {}", entry.artist, entry.album),
                    theme.f(10.5),
                    theme.dim,
                );
                painter.text(
                    rect.right_center() - Vec2::new(8.0, 0.0),
                    Align2::RIGHT_CENTER,
                    config::day_label(entry.ts),
                    theme.f(10.5),
                    theme.dim,
                );
            }
            ui.add_space(16.0);
        } else {
            self.empty_state(ui, "nothing played yet", "start something and it lands here");
        }

        let recent = self.albums.get(&AlbumsKind::Recent).cloned().unwrap_or_default();
        if !recent.is_empty() {
            self.row_header(ui, "recent on the server", Some(("all albums", View::Albums)));
            let items: Vec<(Card, Click)> = recent
                .iter()
                .map(|a| (Card::album(a), Click::Album(a.id.clone())))
                .collect();
            if let Some(click) = self.row(ui, "recents-server", items) {
                self.apply_click(click);
            }
        }
    }

    // ---------------- search ----------------

    fn view_search(&mut self, ui: &mut Ui) {
        let theme = self.theme.clone();
        self.page_title(ui, "search", "songs, albums and artists");

        ui.horizontal(|ui| {
            let mut query = self.search.clone();
            let id = ui.make_persistent_id("search_field");
            let response = ui.add_sized(
                [420.0, 28.0],
                egui::TextEdit::singleline(&mut query)
                    .id(id)
                    .hint_text(theme.name("type to search · ctrl+f"))
                    .font(theme.f(13.0))
                    .text_color(theme.text),
            );
            if self.search_focus {
                response.request_focus();
                self.search_focus = false;
            }
            if response.changed() {
                self.search = query;
                self.schedule_search();
            }
            let entered = ui.input(|i| i.key_pressed(egui::Key::Enter));
            if entered && (response.has_focus() || response.lost_focus()) {
                self.run_search();
            }
            if widgets::accent_button(ui, &theme, "search").clicked() {
                self.run_search();
            }
            if self.loading_search {
                ui.label(
                    RichText::new(theme.name("searching…"))
                        .font(theme.f(11.0))
                        .color(theme.dim),
                );
            }
        });
        ui.add_space(12.0);

        if self.loading_search && self.search_results.is_none() {
            ui.label(RichText::new(theme.name("searching…")).font(theme.f(12.0)).color(theme.dim));
            return;
        }

        let Some(results) = self.search_results.take() else {
            self.empty_state(ui, "nothing searched yet", "type a title, an artist or an album");
            return;
        };

        let song_label = format!("songs ({})", results.songs.len());
        let album_label = format!("albums ({})", results.albums.len());
        let artist_label = format!("artists ({})", results.artists.len());
        let picked = widgets::segments(
            ui,
            &theme,
            &[song_label.as_str(), album_label.as_str(), artist_label.as_str()],
            self.search_tab,
        );
        self.search_tab = picked;
        ui.add_space(12.0);

        match self.search_tab {
            1 => {
                let items: Vec<(Card, Click)> = results
                    .albums
                    .iter()
                    .map(|a| (Card::album(a), Click::Album(a.id.clone())))
                    .collect();
                if let Some(click) = self.grid(ui, items) {
                    self.apply_click(click);
                }
            }
            2 => {
                let items: Vec<(Card, Click)> = results
                    .artists
                    .iter()
                    .map(|a| (Card::artist(a), Click::Artist(a.id.clone())))
                    .collect();
                if let Some(click) = self.grid(ui, items) {
                    self.apply_click(click);
                }
            }
            _ => {
                if results.songs.is_empty() {
                    ui.label(RichText::new(theme.name("no songs found")).font(theme.f(12.0)).color(theme.dim));
                }
                let songs = results.songs.clone();
                self.songs_table(ui, &songs, true);
            }
        }
        self.search_results = Some(results);
    }

    // ---------------- settings ----------------

    fn view_settings(&mut self, ui: &mut Ui) {
        let theme = self.theme.clone();
        self.page_title(ui, "settings", "everything is editable and saved on change");
        self.settings_sessions(ui, &theme);
        ui.add_space(10.0);
        self.settings_server(ui, &theme);
        ui.add_space(10.0);

        if ui.available_width() > 820.0 {
            ui.columns(2, |cols| {
                self.settings_appearance(&mut cols[0], &theme);
                self.settings_playback(&mut cols[1], &theme);
            });
            ui.add_space(10.0);
            ui.columns(2, |cols| {
                self.settings_data(&mut cols[0], &theme);
                self.settings_about(&mut cols[1], &theme);
            });
        } else {
            self.settings_appearance(ui, &theme);
            ui.add_space(10.0);
            self.settings_playback(ui, &theme);
            ui.add_space(10.0);
            self.settings_data(ui, &theme);
            ui.add_space(10.0);
            self.settings_about(ui, &theme);
        }
    }

    fn settings_sessions(&mut self, ui: &mut Ui, theme: &Theme) {
        let active = self.cfg.active_session;
        let sessions = self.cfg.sessions.clone();
        let mut switching = None;
        let mut adding = false;
        let mut removing = false;
        widgets::section_frame(ui, theme, "sessions", |ui| {
            ui.set_min_width(ui.available_width() - 4.0);
            for (index, session) in sessions.iter().enumerate() {
                let is_active = index == active;
                let name = if session.name.trim().is_empty() {
                    "session".to_string()
                } else {
                    session.name.clone()
                };
                let host = crate::config::host_of(&session.url);
                let text = if host.is_empty() || name == host {
                    name
                } else {
                    format!("{name} · {host}")
                };
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(if is_active {
                            format!("> {text}")
                        } else {
                            format!("  {text}")
                        })
                        .font(theme.f(12.0))
                        .color(if is_active { theme.accent } else { theme.text }),
                    );
                    if is_active {
                        ui.label(
                            RichText::new(theme.name("active"))
                                .font(theme.f(10.0))
                                .color(theme.dim),
                        );
                    } else if widgets::ghost_button(ui, theme, "use").clicked() {
                        switching = Some(index);
                    }
                });
            }
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if widgets::ghost_button(ui, theme, "new session").clicked() {
                    adding = true;
                }
                if sessions.len() > 1
                    && widgets::ghost_button(ui, theme, "delete this session").clicked()
                {
                    removing = true;
                }
                ui.label(
                    RichText::new(theme.name(&format!("{} saved", sessions.len())))
                        .font(theme.f(10.0))
                        .color(theme.dim),
                );
            });
        });
        if let Some(index) = switching {
            self.switch_session(index);
        }
        if adding {
            self.add_session();
        }
        if removing {
            self.delete_session();
        }
    }

    fn settings_server(&mut self, ui: &mut Ui, theme: &Theme) {
        widgets::section_frame(ui, theme, "server", |ui| {
            let active = self.cfg.active_session;
            let mut name = self
                .cfg
                .sessions
                .get(active)
                .map(|session| session.name.clone())
                .unwrap_or_default();
            if widgets::field(ui, theme, "name", "home server", &mut name, false) {
                if let Some(session) = self.cfg.sessions.get_mut(active) {
                    session.name = name;
                }
            }
            widgets::field(ui, theme, "address", "https://music.example.com", &mut self.cfg.server_url, false);
            widgets::field(ui, theme, "username", "nav", &mut self.cfg.username, false);
            widgets::field(ui, theme, "password", "••••••", &mut self.cfg.password, true);
            ui.add_space(6.0);
            widgets::toggle(ui, theme, "use the demo library instead", &mut self.cfg.demo);
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if widgets::accent_button(ui, theme, "test connection").clicked() {
                    self.test_connection();
                }
                if widgets::ghost_button(ui, theme, "apply now").clicked() {
                    self.save_sessions();
                    crate::config::save(&self.cfg);
                    self.load_active_session();
                    self.set_toast("settings saved");
                }
            });
            if !self.status.is_empty() {
                ui.label(RichText::new(theme.name(&self.status)).font(theme.f(10.5)).color(theme.dim));
            }
        });
    }

    fn settings_appearance(&mut self, ui: &mut Ui, theme: &Theme) {
        widgets::section_frame(ui, theme, "appearance", |ui| {
            ui.horizontal_wrapped(|ui| {
                let labels = ["TUI", "GUI", "noctalia"];
                let selected = match self.cfg.theme {
                    ThemeKind::Tui => 0,
                    ThemeKind::Gui => 1,
                    ThemeKind::Noctalia => 2,
                };
                let picked = widgets::segments(ui, theme, &labels, selected);
                self.cfg.theme = match picked {
                    0 => ThemeKind::Tui,
                    1 => ThemeKind::Gui,
                    _ => ThemeKind::Noctalia,
                };
            });
            if self.cfg.theme == ThemeKind::Noctalia {
                let text = if self.noctalia_loaded() {
                    format!("colors from {} · reloads on save", self.noctalia_file())
                } else {
                    format!("{} not found or empty · showing gui colors", self.noctalia_file())
                };
                ui.label(RichText::new(text).font(theme.f(10.5)).color(theme.dim));
            }
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(theme.name("names"))
                        .font(theme.f(11.0))
                        .color(theme.dim),
                );
                let labels = ["lower", "Title", "UPPER"];
                let selected = match self.cfg.text_case {
                    TextCase::Lower => 0,
                    TextCase::Title => 1,
                    TextCase::Upper => 2,
                };
                let picked = widgets::segments(ui, theme, &labels, selected);
                self.cfg.text_case = match picked {
                    0 => TextCase::Lower,
                    1 => TextCase::Title,
                    _ => TextCase::Upper,
                };
            });
            ui.add_space(6.0);
            let sans_fonts: Vec<String> = self.fonts.iter().map(|font| font.family.clone()).collect();
            let mono_fonts: Vec<String> = self
                .fonts
                .iter()
                .filter(|font| font.mono)
                .map(|font| font.family.clone())
                .collect();
            font_picker(ui, theme, "font", "font_sans", &mut self.cfg.font_sans, &sans_fonts);
            font_picker(ui, theme, "mono font", "font_mono", &mut self.cfg.font_mono, &mono_fonts);
            ui.label(
                RichText::new(theme.name(&format!(
                    "{} fonts from the system",
                    self.fonts.len()
                )))
                .font(theme.f(10.0))
                .color(theme.dim),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if self.cfg.theme == ThemeKind::Noctalia {
                    return;
                }
                ui.label(RichText::new("accent").font(theme.f(11.0)).color(theme.dim));
                for (name, rgb) in ACCENTS {
                    let (rect, response) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                    let color = egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                    ui.painter().circle_filled(rect.center(), 8.0, color);
                    if self.cfg.accent == *rgb {
                        ui.painter()
                            .circle_stroke(rect.center(), 10.0, Stroke::new(1.0_f32, theme.text));
                    }
                    if response.clicked() {
                        self.cfg.accent = *rgb;
                    }
                    response.on_hover_text(*name);
                }
            });
            let mut tone = self.cfg.bg_tone as f32;
            if widgets::slider_row(ui, theme, "lightness", &mut tone, 0.0..=40.0, "") {
                self.cfg.bg_tone = tone as u8;
            }
            widgets::slider_row(ui, theme, "corner radius", &mut self.cfg.radius, 0.0..=24.0, "px");
            let mut font = self.cfg.font_scale;
            if widgets::slider_row(ui, theme, "text size", &mut font, 0.8..=1.4, "x") {
                self.cfg.font_scale = font;
            }
            widgets::toggle(ui, theme, "cover art", &mut self.cfg.cover_art);
            widgets::toggle(ui, theme, "borders", &mut self.cfg.borders);
            widgets::toggle(ui, theme, "compact layout", &mut self.cfg.compact);
        });
    }

    fn settings_playback(&mut self, ui: &mut Ui, theme: &Theme) {
        widgets::section_frame(ui, theme, "playback", |ui| {
            widgets::slider_row(ui, theme, "volume", &mut self.cfg.volume, 0.0..=1.2, "");
            widgets::toggle(ui, theme, "ask the server for mp3", &mut self.cfg.transcode);
            let mut bitrate = self.cfg.bitrate as f32;
            if widgets::slider_row(ui, theme, "max bitrate", &mut bitrate, 64.0..=320.0, " kbps") {
                self.cfg.bitrate = bitrate as u32;
            }
            ui.label(
                RichText::new(self.audio.status())
                    .font(theme.f(10.5))
                    .color(if self.audio.error.is_some() { theme.accent } else { theme.dim }),
            );
        });
    }

    fn settings_data(&mut self, ui: &mut Ui, theme: &Theme) {
        widgets::section_frame(ui, theme, "data", |ui| {
            ui.label(
                RichText::new(theme.name(&format!("{} plays recorded", self.history.len())))
                    .font(theme.f(11.0))
                    .color(theme.dim),
            );
            let (used, limit) = self.covers.usage_mb();
            ui.label(
                RichText::new(theme.name(&format!("cover cache: {used:.1} MB of {limit:.0} MB")))
                    .font(theme.f(11.0))
                    .color(theme.dim),
            );
            let mut stats_path = self.cfg.stats_path.clone();
            if widgets::field(ui, theme, "stats file", "~/Navely/stats.json", &mut stats_path, false) {
                self.cfg.stats_path = stats_path;
                self.reload_stats();
            }
            ui.label(
                RichText::new(theme.name(&format!("year stats: {}", self.stats_file_label())))
                    .font(theme.f(10.0))
                    .color(theme.dim),
            );
            ui.label(
                RichText::new(theme.name(&format!(
                    "settings: {}",
                    config::settings_file().display()
                )))
                .font(theme.f(10.0))
                .color(theme.dim),
            );
            ui.add_space(6.0);
            let mut cache_mb = self.cfg.cache_limit_mb as f32;
            if widgets::slider_row(ui, theme, "cache limit", &mut cache_mb, 16.0..=512.0, " MB") {
                self.cfg.cache_limit_mb = cache_mb as u32;
                self.covers.set_limit(cache_mb as u32);
            }
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if widgets::ghost_button(ui, theme, "clear history").clicked() {
                    self.history.clear();
                    config::save_history(&config::stats_file(&self.cfg), &self.history);
                    self.set_toast("history cleared");
                }
                if widgets::ghost_button(ui, theme, "drop cover cache").clicked() {
                    self.drop_cover_cache();
                    self.set_toast("cover cache dropped");
                }
                if widgets::ghost_button(ui, theme, "reset settings").clicked() {
                    self.cfg = Config::default();
                    self.cfg.normalise_sessions();
                    config::save(&self.cfg);
                    self.load_active_session();
                    self.set_toast("settings reset");
                }
            });
        });
    }

    fn settings_about(&mut self, ui: &mut Ui, theme: &Theme) {
        widgets::section_frame(ui, theme, "about", |ui| {
            ui.label(
                RichText::new(theme.name(&format!("navely {}", env!("CARGO_PKG_VERSION"))))
                    .font(theme.f(12.0))
                    .color(theme.text),
            );
            ui.label(
                                        RichText::new(theme.name("egui + wgpu · subsonic api 1.16.1"))
                    .font(theme.f(10.5))
                    .color(theme.dim),
            );
            ui.label(
                RichText::new("github.com/999avelyzzzz/Navely")
                    .font(theme.f(10.5))
                    .color(theme.dim),
            );
        });
    }
}

// ---------------- helpers ----------------

fn year_stats(history: &[HistoryEntry], year: i32) -> YearStats {
    let mut stats = YearStats {
        plays: 0,
        minutes: 0,
        artists: Vec::new(),
        albums: Vec::new(),
        songs: Vec::new(),
        genres: Vec::new(),
        months: [0; 12],
    };
    let mut artists: HashMap<String, usize> = HashMap::new();
    let mut albums: HashMap<String, usize> = HashMap::new();
    let mut songs: HashMap<(String, String), usize> = HashMap::new();
    let mut genres: HashMap<String, usize> = HashMap::new();
    let mut seconds: u64 = 0;

    for entry in history {
        if year != i32::MIN && config::year_of(entry.ts) != year {
            continue;
        }
        stats.plays += 1;
        seconds += entry.duration as u64;
        *artists.entry(entry.artist.clone()).or_insert(0usize) += 1;
        *albums.entry(entry.album.clone()).or_insert(0usize) += 1;
        *songs
            .entry((entry.title.clone(), entry.artist.clone()))
            .or_insert(0usize) += 1;
        if !entry.genre.is_empty() {
            *genres.entry(entry.genre.clone()).or_insert(0usize) += 1;
        }
        let (_, month, _) = config::ymd(entry.ts);
        if (1..=12).contains(&month) {
            stats.months[(month - 1) as usize] += 1;
        }
    }

    stats.minutes = seconds / 60;
    stats.artists = sort_map(artists);
    stats.albums = sort_map(albums);
    stats.genres = sort_map(genres);
    stats.songs = {
        let mut list: Vec<(String, String, usize)> = songs
            .into_iter()
            .map(|((title, artist), count)| (title, artist, count))
            .collect();
        list.sort_by(|a, b| b.2.cmp(&a.2));
        list
    };
    stats
}

fn sort_map(map: HashMap<String, usize>) -> Vec<(String, usize)> {
    let mut list: Vec<(String, usize)> = map.into_iter().filter(|(k, _)| !k.is_empty()).collect();
    list.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    list
}

fn font_picker(
    ui: &mut Ui,
    theme: &Theme,
    label: &str,
    id: &str,
    value: &mut String,
    families: &[String],
) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(150.0, 26.0), Sense::hover());
        ui.painter().text(
            rect.left_center(),
            Align2::LEFT_CENTER,
            theme.name(label),
            theme.f(12.0),
            theme.dim,
        );
        let selected = if value.is_empty() {
            theme.name("default")
        } else {
            value.clone()
        };
        egui::ComboBox::from_id_salt(id)
            .selected_text(
                RichText::new(selected)
                    .font(theme.f(12.0))
                    .color(theme.text),
            )
            .width(230.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(value, String::new(), theme.name("default"));
                egui::ScrollArea::vertical()
                    .max_height(260.0)
                    .show(ui, |ui| {
                        for family in families {
                            ui.selectable_value(value, family.clone(), family);
                        }
                    });
            });
    });
}

fn stat_grid(ui: &mut Ui, theme: &Theme, stats: &[(&str, String, &str)]) {
    let width = ((ui.available_width() - 3.0 * 12.0) / 4.0).max(120.0);
    ui.horizontal_wrapped(|ui| {
        for (label, value, hint) in stats {
            let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 84.0), Sense::hover());
            let painter = ui.painter();
            let painter = painter.with_clip_rect(rect);
            painter.rect_filled(rect, theme.rounding(), theme.panel);
            if let Some(stroke) = theme.outline() {
                painter.rect_stroke(rect, theme.rounding(), stroke);
            }
            let _ = response;
            painter.text(
                rect.left_top() + Vec2::new(14.0, 12.0),
                Align2::LEFT_TOP,
                theme.name(label),
                theme.f(9.5),
                theme.accent,
            );
            painter.text(
                rect.left_top() + Vec2::new(14.0, 30.0),
                Align2::LEFT_TOP,
                value,
                theme.f(24.0),
                theme.text,
            );
            painter.text(
                rect.left_bottom() + Vec2::new(14.0, -14.0),
                Align2::LEFT_BOTTOM,
                *hint,
                theme.f(10.0),
                theme.dim,
            );
        }
    });
}

fn rank_list(ui: &mut Ui, theme: &Theme, rows: Vec<(String, String)>) {
    if rows.is_empty() {
        ui.label(RichText::new("nothing yet").font(theme.f(11.0)).color(theme.dim));
        return;
    }
    for (index, (left, right)) in rows.iter().enumerate() {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
        let painter = ui.painter();
        painter.text(
            rect.left_center(),
            Align2::LEFT_CENTER,
            format!("{:02}", index + 1),
            theme.f(10.0),
            theme.dim,
        );
        painter.text(
            rect.left_center() + Vec2::new(26.0, 0.0),
            Align2::LEFT_CENTER,
            left,
            theme.f(12.0),
            theme.text,
        );
        painter.text(
            rect.right_center(),
            Align2::RIGHT_CENTER,
            right,
            theme.f(10.0),
            theme.dim,
        );
    }
}

fn month_bars(ui: &mut Ui, theme: &Theme, months: &[usize; 12]) {
    let width = ui.available_width();
    let height = 96.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter();
    let max = months.iter().copied().max().unwrap_or(1).max(1) as f32;
    let slot = rect.width() / 12.0;
    let names = ["J", "F", "M", "A", "M", "J", "J", "A", "S", "O", "N", "D"];
    for (index, count) in months.iter().enumerate() {
        let ratio = (*count as f32 / max).clamp(0.02, 1.0);
        let bar_height = (height - 26.0) * ratio;
        let x = rect.left() + slot * index as f32 + slot * 0.5;
        let bar = Rect::from_min_size(
            egui::pos2(x - slot * 0.22, rect.bottom() - 20.0 - bar_height),
            Vec2::new(slot * 0.44, bar_height),
        );
        painter.rect_filled(bar, theme.rounding(), if *count > 0 { theme.accent } else { theme.panel_alt });
        painter.text(
            egui::pos2(x, rect.bottom() - 6.0),
            Align2::CENTER_BOTTOM,
            names[index],
            theme.f(9.5),
            theme.dim,
        );
    }
}
