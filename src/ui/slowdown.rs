//! A quiet place to put on the day's record and let it play through.

use std::time::{Duration, Instant};

use egui::{Color32, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::backend::Req;
use crate::made_for_you::{Day, Store};
use crate::model::Target;
use crate::slowdown::{Album, Editions, Taste};
use crate::theme::{self, icon};

use super::{Action, App, LIKED_MUSIC, Page, widgets};

#[derive(Default)]
pub(super) struct State {
    editions: Editions,
    day: Option<Day>,
    check: Option<Instant>,
    round: u64,
    loading: bool,
}

impl State {
    pub(super) fn reset(&mut self) {
        *self = Self { round: self.round + 1, ..Self::default() };
    }

    fn album(&self, clean: bool) -> Option<&Album> {
        self.editions.album(self.day?, clean)
    }
}

#[derive(Clone, Copy)]
struct RecordProgress {
    index: usize,
    seconds: f32,
    ended: bool,
}

impl RecordProgress {
    /// Slowdown can advance only after a track ends, including a gapless handoff.
    fn completed(self) -> usize {
        self.index + usize::from(self.ended)
    }
}

impl App {
    fn slowdown_store(&self) -> Store {
        Store::scoped(self.backend.data_dir(), "slowdown", self.offline_playlist_scope.as_ref())
    }

    pub(super) fn slowdown_request(&mut self) -> Option<Req> {
        if self.queue.slowdown && !self.ended && self.slowdown.day.is_some() {
            return None;
        }
        let local = jiff::Zoned::now();
        let day = Day::of(&local);
        self.slowdown.check = Some(Instant::now() + Day::refresh_after(&local));
        if self.slowdown.day != Some(day) {
            self.slowdown.editions = self.slowdown_store().read("editions.json").unwrap_or_default();
            self.slowdown.day = Some(day);
            self.slowdown.loading = false;
            self.slowdown.round += 1;
        }
        if self.slowdown.loading || self.slowdown.editions.album(day, self.hide_explicit).is_some() {
            return None;
        }

        let mut taste = Taste::default();
        taste.tracks(self.recent.songs(), 5, self.hide_explicit);
        if let Some(history) = &self.history {
            taste.tracks(history, 3, self.hide_explicit);
        }
        let liked = self.opened(LIKED_MUSIC);
        if let Some(liked) = liked {
            taste.tracks(&liked.c.tracks, 3, self.hide_explicit);
        }
        if let Some(library) = &self.library {
            taste.cards(&library.albums, 8);
        }
        let use_history = self.logged_in && self.history.is_none() && liked.is_none();
        self.slowdown.round += 1;
        self.slowdown.loading = true;
        Some(Req::Slowdown {
            round: self.slowdown.round, taste, recent: self.slowdown.editions.recent.clone(),
            use_history, clean: self.hide_explicit,
        })
    }

    pub(super) fn tick_slowdown(&mut self, ctx: &egui::Context, refocused: bool) {
        if self.page != Page::Slowdown {
            return;
        }
        let now = Instant::now();
        if refocused || self.slowdown.check.is_none_or(|check| check <= now) {
            let local = jiff::Zoned::now();
            self.slowdown.check = Some(now + Day::refresh_after(&local));
            if self.slowdown.day != Some(Day::of(&local)) && let Some(req) = self.slowdown_request() {
                self.backend.request(req);
            }
        }
        if let Some(check) = self.slowdown.check {
            ctx.request_repaint_after(check.saturating_duration_since(now));
        }
    }

    pub(super) fn receive_slowdown(&mut self, round: u64, album: Option<Album>) {
        let today = Day::today();
        if round != self.slowdown.round || self.slowdown.day != Some(today) {
            return;
        }
        self.slowdown.loading = false;
        if let Some(album) = album.filter(|a| a.eligible(self.hide_explicit)) {
            self.slowdown.editions.remember(today, album);
            if let Err(e) = self.slowdown_store().write("editions.json", &self.slowdown.editions) {
                log::warn!("couldn't remember the Slowdown album: {e:#}");
            }
        }
    }

    fn slowdown_progress(&self, album: &Album) -> Option<RecordProgress> {
        let (queue, source, seconds, ended) = if self.queue.slowdown {
            (&self.queue, self.queue_source.as_ref(), self.current_at().as_secs_f32(), self.ended)
        } else {
            let record = self.parked_slowdown.as_ref()?;
            (&record.queue, record.point.source.as_ref(), record.point.position_ms as f32 / 1000.0, record.point.ended)
        };
        if !matches!(source, Some(Target::Album(id)) if id == &album.id) {
            return None;
        }
        let current = queue.current()?;
        let index = queue.index.filter(|&i| album.tracks.get(i).is_some_and(|t| t.id == current.id))
            .or_else(|| album.tracks.iter().position(|t| t.id == current.id))?;
        Some(RecordProgress { index, seconds, ended })
    }

    pub(super) fn play_slowdown(&mut self) {
        if self.jam.active() || self.page != Page::Slowdown {
            return;
        }
        let Some(album) = self.slowdown.album(self.hide_explicit) else { return };
        let ongoing = self.slowdown_progress(album).is_some_and(|progress| !progress.ended);
        let album = album.clone();
        if !self.queue.slowdown {
            self.parked_normal = self.park_playback();
            if let Some(record) = self.parked_slowdown.take().filter(|_| ongoing) {
                self.restore_parked(record);
            }
        }
        if ongoing && self.queue.slowdown {
            self.toggle();
        } else {
            self.start_slowdown(album);
        }
    }
}

const PAPER: Color32 = Color32::from_rgb(247, 241, 230);
const MUTED: Color32 = Color32::from_rgb(187, 176, 161);
const LINE: Color32 = Color32::from_rgb(72, 61, 51);

pub(super) fn page(app: &mut App, ui: &mut Ui, now: f64) {
    let width = ui.available_width().min(450.0).max(1.0);
    let inset = ((ui.available_width() - width) / 2.0).max(0.0);
    let mut play = false;
    let mut retry = false;
    ui.add_space(8.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(inset);
        egui::Frame::new().fill(Color32::from_rgb(31, 26, 23)).corner_radius(20)
            .stroke(Stroke::new(1.0, LINE)).inner_margin(egui::Margin::same(14)).show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width((width - 30.0).max(1.0));
                    ui.vertical_centered(|ui| {
                        let album = app.slowdown.album(app.hide_explicit);
                        ui.add_space(8.0);
                        ui.label(RichText::new(tr!("nav-slowdown")).font(theme::semibold(31.0)).color(PAPER));
                        ui.label(RichText::new(tr!("slowdown-today")).font(theme::regular(13.0)).color(MUTED));
                        ui.add_space(16.0);
                        sleeve(ui, album);
                        ui.add_space(18.0);
                        if let Some(album) = album {
                            play = album_details(app, ui, album);
                        } else if app.slowdown.loading {
                            widgets::loader(ui);
                            ui.label(RichText::new(tr!("slowdown-loading")).color(MUTED));
                        } else {
                            ui.label(RichText::new(tr!("slowdown-unavailable")).color(PAPER));
                            retry = widgets::pill(ui, tr!("ui-try-again"), None, false).clicked();
                        }
                        ui.add_space(8.0);
                    });
                    if app.slowdown.album(app.hide_explicit).is_some() {
                        section_header(ui, tr!("settings-lyrics"));
                        record_lyrics(app, ui, now);
                        if let Some(album) = app.slowdown.album(app.hide_explicit) {
                            tracklist(ui, album, app.slowdown_progress(album));
                        }
                        ui.add_space(8.0);
                    }
                });
            });
    });
    if play {
        app.actions.push(Action::PlaySlowdown);
    } else if retry {
        app.refresh();
    }
}

fn album_details(app: &App, ui: &mut Ui, album: &Album) -> bool {
    ui.label(RichText::new(&album.title).font(theme::bold(26.0)).color(PAPER));
    if !album.artist.is_empty() {
        ui.label(RichText::new(&album.artist).font(theme::regular(15.0)).color(MUTED));
    }
    let count = tr!("status-songs", count = album.tracks.len());
    let duration: Option<u32> = album.tracks.iter().map(|t| t.duration).sum();
    let details = match duration.filter(|&s| s >= 60) {
        Some(s) => format!("{count} · {}", tr!("slowdown-minutes", count = s / 60)),
        None => count,
    };
    ui.label(RichText::new(details).font(theme::regular(12.0)).color(MUTED));
    ui.add_space(14.0);
    let progress = app.slowdown_progress(album);
    let active = progress.is_some_and(|progress| !progress.ended);
    let playing = app.queue.slowdown && active && app.playing();
    let loading = app.queue.slowdown && active && app.buffering;
    if let Some(RecordProgress { index: i, seconds: current, ended }) = progress {
        let title = &album.tracks[i].title;
        let location = if ended {
            tr!("slowdown-finished").to_owned()
        } else {
            tr!("slowdown-track", number = i + 1, total = album.tracks.len(), title = title.as_str())
        };
        ui.label(RichText::new(location).font(theme::regular(13.0)).color(PAPER));
        let within = album.tracks[i].duration.filter(|&s| s > 0).map_or(0.0, |s| (current / s as f32).clamp(0.0, 1.0));
        let progress = if ended {
            1.0
        } else if let Some(total) = duration.filter(|&s| s > 0) {
            let before: u32 = album.tracks[..i].iter().filter_map(|t| t.duration).sum();
            let here = album.tracks[i].duration.unwrap_or_default() as f32 * within;
            (before as f32 + here) / total as f32
        } else {
            (i as f32 + within) / album.tracks.len() as f32
        };
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width().min(250.0), 3.0), Sense::hover());
        ui.painter().rect_filled(rect, 1.5, LINE);
        ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(rect.width() * progress, rect.height())), 1.5, theme::af::SIGNAL);
        ui.add_space(12.0);
        if playing {
            ui.ctx().request_repaint_after(Duration::from_millis(250));
        }
    }
    let (label, glyph) = if loading {
        (tr!("slowdown-buffering"), icon::PAUSE)
    } else if playing {
        (tr!("ui-pause"), icon::PAUSE)
    } else if active {
        (tr!("slowdown-resume"), icon::PLAY)
    } else if progress.is_some() {
        (tr!("nav-listen-again"), icon::PLAY)
    } else {
        (tr!("slowdown-play"), icon::PLAY)
    };
    let clicked = ui.add_enabled_ui(!app.jam.active() && !loading, |ui| widgets::pill(ui, label, Some(glyph), true)).inner.clicked();
    if app.jam.active() {
        ui.label(RichText::new(tr!("slowdown-jam")).color(MUTED));
    }
    clicked
}

fn section_header(ui: &mut Ui, title: &str) {
    ui.add_space(10.0);
    let (rule, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(rule.x_range(), rule.center().y, Stroke::new(1.0, LINE));
    ui.add_space(10.0);
    ui.label(RichText::new(title).font(theme::semibold(18.0)).color(PAPER));
}

fn record_lyrics(app: &mut App, ui: &mut Ui, now: f64) {
    if !app.queue.slowdown {
        ui.label(RichText::new(tr!("slowdown-lyrics-start")).font(theme::regular(13.0)).color(MUTED));
        return;
    }
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 190.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        let mut panel = ui.new_child(egui::UiBuilder::new().id_salt("slowdown-lyrics").max_rect(rect));
        panel.set_clip_rect(rect.intersect(ui.clip_rect()));
        let ctx = ui.ctx().clone();
        let light = theme::set_mode(&ctx, false);
        super::nowplaying::lyrics_panel(app, &mut panel, rect, now, true);
        theme::set_mode(&ctx, light);
    }
}

fn tracklist(ui: &mut Ui, album: &Album, progress: Option<RecordProgress>) {
    section_header(ui, tr!("slowdown-tracklist"));
    let completed = progress.map_or(0, RecordProgress::completed);
    ui.label(RichText::new(tr!("slowdown-listened-count", count = completed, total = album.tracks.len()))
        .font(theme::regular(12.0)).color(MUTED));
    ui.add_space(5.0);
    for (index, track) in album.tracks.iter().enumerate() {
        let done = index < completed;
        let current = progress.is_some_and(|p| !p.ended && p.index == index);
        let accent = theme::af::SIGNAL;
        let width = ui.available_width();
        let duration = track.duration.map(super::fmt_time);
        let text_width = (width - 40.0 - if duration.is_some() { 45.0 } else { 0.0 }).max(1.0);
        let ink = if current { accent } else { PAPER };
        let title = widgets::galley_wrapped(ui, &track.title, theme::semibold(14.0), ink, text_width, 2);
        let (row, _) = ui.allocate_exact_size(vec2(width, (title.size().y + 12.0).max(38.0)), Sense::hover());
        if !ui.is_rect_visible(row) {
            continue;
        }
        if current {
            ui.painter().rect_filled(row, 7.0, Color32::from_rgb(54, 44, 32));
        }
        let center = pos2(row.left() + 16.0, row.center().y);
        if done {
            widgets::icon_at(ui, center, icon::CHECK, 17.0, accent);
        } else {
            ui.painter().text(center, egui::Align2::CENTER_CENTER, index + 1, theme::regular(13.0), if current { accent } else { MUTED });
        }
        ui.painter().galley(pos2(row.left() + 34.0, row.center().y - title.size().y / 2.0), title, ink);
        if let Some(duration) = duration {
            ui.painter().text(pos2(row.right() - 6.0, row.center().y), egui::Align2::RIGHT_CENTER, duration, theme::regular(12.0), MUTED);
        }
    }
}

#[cfg(test)]
mod progress_tests {
    use super::RecordProgress;

    #[test]
    fn counts_finished_songs_including_the_last_one_only_once_it_ends() {
        assert_eq!(RecordProgress { index: 0, seconds: 15.0, ended: false }.completed(), 0);
        assert_eq!(RecordProgress { index: 2, seconds: 130.0, ended: false }.completed(), 2);
        assert_eq!(RecordProgress { index: 2, seconds: 130.0, ended: true }.completed(), 3);
    }
}

fn sleeve(ui: &mut Ui, album: Option<&Album>) {
    let width = ui.available_width().min(335.0).max(1.0);
    let edge = width * 0.76;
    let (rect, _) = ui.allocate_exact_size(vec2(width, edge + 12.0), Sense::hover());
    let art = Rect::from_min_size(rect.min + vec2(1.0, 3.0), vec2(edge, edge));
    let center = pos2(rect.right() - edge * 0.46, art.center().y);
    let radius = edge * 0.45;
    let painter = ui.painter();
    painter.circle_filled(center + vec2(0.0, 5.0), radius, Color32::from_black_alpha(75));
    painter.circle(center, radius, Color32::from_rgb(17, 16, 17), Stroke::new(1.0, LINE));
    for i in 0..14 {
        let color = if i % 3 == 0 { 54 } else { 35 };
        painter.circle_stroke(center, radius * (0.95 - i as f32 * 0.044), Stroke::new(1.0, Color32::from_gray(color)));
    }
    let label = center + vec2(radius * 0.04, 0.0);
    painter.circle_filled(label, radius * 0.27, Color32::from_rgb(147, 105, 57));
    painter.circle_filled(center, 2.0, Color32::from_gray(16));
    painter.rect_filled(art.translate(vec2(1.0, 5.0)), 8.0, Color32::from_black_alpha(110));
    painter.rect_filled(art, 8.0, Color32::from_rgb(53, 43, 35));
    widgets::icon_at(ui, art.center(), icon::DISC_3, 48.0, MUTED);
    if let Some(album) = album {
        if let Some(track) = album.tracks.first().filter(|t| crate::downloads::is_listed(t)) {
            let local = format!("{}{}", crate::images::FILE_COVER, track.id);
            widgets::paint_when_ready(ui, &local, art, 8.0, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)));
        }
        let px = (art.width() * ui.ctx().pixels_per_point()) as u32;
        if let Some(cover) = crate::model::pick_thumb(&album.thumbs, px) {
            widgets::paint_when_ready(ui, &crate::model::sized(&cover.url, px.clamp(224, 768)), art, 8.0, cover.square_uv());
        }
    }
    painter.rect_stroke(art, 8.0, Stroke::new(1.0, Color32::from_white_alpha(30)), StrokeKind::Inside);
}
