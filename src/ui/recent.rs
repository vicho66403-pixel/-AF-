//! Home shortcuts for the last songs and the artists, albums and lists they came from.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::model::{Card, Shelf, ShelfKind, Target, Thumb, Track};
use crate::theme::{self, icon};

use super::{Action, App, widgets};

const TILE_COUNT: usize = 6;
const HISTORY_LIMIT: usize = 32;

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Recent {
    scope: Option<(String, String)>,
    cards: Vec<Card>,
    #[serde(skip)]
    generation: u64,
}

impl Recent {
    pub(super) fn songs(&self) -> impl Iterator<Item = &Track> {
        self.cards.iter().filter_map(|card| match &card.target {
            Target::Song(track) => Some(track),
            _ => None,
        })
    }

    pub(super) fn switch_scope(&mut self, scope: Option<(String, String)>) {
        if self.scope != scope {
            self.cards.clear();
            self.scope = scope;
        }
    }

    fn record(&mut self, cards: Vec<Card>) {
        let mut keys = HashSet::new();
        self.cards = cards.into_iter().map(|mut card| {
            if card.thumbs.is_empty() && let Some(previous) = self.cards.iter().find(|c| key(&c.target) == key(&card.target)) {
                card.thumbs.clone_from(&previous.thumbs);
            }
            card
        }).chain(self.cards.iter().cloned())
            .filter(|c| {
                let (kind, id) = key(&c.target);
                keys.insert((kind, id.to_owned()))
            })
            .take(HISTORY_LIMIT)
            .collect();
    }

    pub(super) fn forget_playlist(&mut self, id: &str) {
        self.cards.retain(|c| !matches!(&c.target, Target::Playlist(p) if p == id));
    }

    pub(super) fn artist_picture(&mut self, id: &str, url: &str) {
        for card in self.cards.iter_mut().filter(|c| matches!(&c.target, Target::Artist(artist) if artist == id)) {
            if card.thumbs.is_empty() {
                card.thumbs.push(artist_thumb(url));
            }
        }
    }
}

fn artist_thumb(url: &str) -> Thumb {
    Thumb { url: url.to_owned(), width: 160, height: 160 }
}

fn key(target: &Target) -> (u8, &str) {
    match target {
        Target::Song(track) => (0, &track.id),
        Target::Artist(id) => (1, id),
        Target::Playlist(id) => (2, id),
        Target::Album(id) => (3, id),
    }
}

fn shortcut(title: String, target: Target, thumbs: Vec<Thumb>) -> Card {
    Card { title, subtitle: String::new(), thumbs, round: matches!(target, Target::Artist(_)), target, links: vec![], album: None }
}

fn track_shortcuts(track: &Track) -> impl Iterator<Item = Card> {
    let song = shortcut(track.title.clone(), Target::Song(track.clone()), track.thumbs.clone());
    let album = track.album.as_ref().and_then(|a| {
        Some(shortcut(a.name.clone(), Target::Album(a.id.clone()?), track.thumbs.clone()))
    });
    let artist = track.artists.iter().find_map(|a| {
        Some(shortcut(a.name.clone(), Target::Artist(a.id.clone()?), vec![]))
    });
    [Some(song), album, artist].into_iter().flatten()
}

fn listen_again(shelves: &[Shelf]) -> Vec<Card> {
    shelves.iter().filter(|s| s.is_listen_again())
        .flat_map(|s| match &s.kind {
            ShelfKind::Cards(cards) => cards.iter().filter(|c| !matches!(&c.target, Target::Playlist(id) if id.starts_with("RD"))).cloned().collect(),
            ShelfKind::Songs { tracks, .. } => tracks.iter().flat_map(track_shortcuts).collect::<Vec<_>>(),
        })
        .collect()
}

/// Keep the most recent item of each available kind, then fill in order of listening.
fn tiles<'a>(cards: impl Iterator<Item = &'a Card>, hide_explicit: bool) -> Vec<&'a Card> {
    let mut keys = HashSet::new();
    let candidates: Vec<_> = cards.filter(|c| {
        let id = key(&c.target);
        !id.1.is_empty() && !c.title.trim().is_empty()
            && !matches!(&c.target, Target::Song(t) if t.explicit && hide_explicit)
            && keys.insert(id)
    }).collect();
    let mut kinds = HashSet::new();
    let mut selected: Vec<_> = candidates.iter().enumerate().filter_map(|(i, c)| kinds.insert(key(&c.target).0).then_some(i)).collect();
    for i in 0..candidates.len() {
        if selected.len() == TILE_COUNT {
            break;
        }
        if !selected.contains(&i) {
            selected.push(i);
        }
    }
    selected.sort_unstable();
    selected.into_iter().map(|i| candidates[i]).collect()
}

impl App {
    pub(super) fn remember_recent_play(&mut self) {
        if self.recent.generation == self.generation || self.jam.guest() || !self.audio.status.has_started(self.generation) {
            return;
        }
        self.recent.generation = self.generation;
        let Some(track) = self.current() else { return };
        let mut cards = Vec::with_capacity(4);
        if let Some((_, title, target)) = self.playing_from() {
            let thumbs = match &target {
                Target::Album(id) | Target::Playlist(id) => self.opened(id).map(|o| o.c.thumbs.clone()).or_else(|| {
                    let library = self.library.as_ref()?;
                    library.playlists.iter().chain(&library.albums).find(|c| c.target == target).map(|c| c.thumbs.clone())
                }).unwrap_or_else(|| {
                    if track.album.as_ref().and_then(|a| a.id.as_deref()) == Some(id) { track.thumbs.clone() } else { Vec::new() }
                }),
                Target::Artist(id) => self.artist.as_ref().filter(|a| &a.id == id).map(|a| a.banner.clone()).unwrap_or_default(),
                Target::Song(_) => Vec::new(),
            };
            cards.push(shortcut(title, target, thumbs));
        }
        cards.extend(track_shortcuts(track).map(|mut card| {
            if let Target::Artist(id) = &card.target && let Some(Some(pic)) = self.artist_pics.get(id) {
                card.thumbs.push(artist_thumb(&pic.url));
            }
            card
        }));
        self.recent.record(cards);
    }
}

pub(super) fn show(app: &mut App, ui: &mut egui::Ui) {
    if app.home_mood {
        return;
    }
    let fallback = app.home.as_ref().filter(|_| app.logged_in).map(|h| listen_again(&h.shelves)).unwrap_or_default();
    let history: Vec<_> = app.history.iter().flatten().take(HISTORY_LIMIT).flat_map(track_shortcuts).collect();
    let mut cards: Vec<_> = tiles(app.recent.cards.iter().chain(&fallback).chain(&history), app.hide_explicit).into_iter().cloned().collect();
    if cards.is_empty() {
        return;
    }

    for card in &mut cards {
        let Target::Artist(id) = &card.target else { continue };
        if !card.thumbs.is_empty() {
            continue;
        }
        if let Some(art) = app.library.iter().flat_map(|library| &library.artists).chain(&fallback)
            .find(|other| other.target == card.target && !other.thumbs.is_empty())
        {
            card.thumbs.clone_from(&art.thumbs);
        } else if let Some(Some(pic)) = app.artist_pics.get(id) {
            card.thumbs.push(artist_thumb(&pic.url));
        } else {
            app.request_artist_picture(id.clone(), card.title.clone());
        }
    }

    widgets::shelf_header(ui, crate::tr!("nav-recently-played"), None, None, None);
    let width = (ui.available_width().min(640.0) - 8.0) / 2.0;
    ui.spacing_mut().item_spacing.y = 8.0;
    for row in cards.chunks(2) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for card in row {
                if tile(ui, card, width) {
                    app.actions.push(Action::Open(card.target.clone()));
                }
            }
        });
    }
}

fn tile(ui: &mut egui::Ui, card: &Card, width: f32) -> bool {
    use egui::{CornerRadius, CursorIcon, Rect, Sense, Stroke, StrokeKind, pos2, vec2};
    let (kind, glyph) = match card.target {
        Target::Song(_) => (crate::tr!("ui-song"), icon::MUSIC),
        Target::Artist(_) => (crate::tr!("ui-artist"), icon::USER),
        Target::Playlist(_) => (crate::tr!("transfer-playlist"), icon::LIST_MUSIC),
        Target::Album(_) => (crate::tr!("ui-album"), icon::DISC_3),
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width, 60.0_f32.max(widgets::least_target(ui.ctx()))), Sense::click());
    let label = crate::tr!("nav-recent-item", title = card.title.as_str(), kind = kind);
    let response = widgets::named(response, &label).on_hover_cursor(CursorIcon::PointingHand);
    let engaged = response.hovered() || response.has_focus();
    let fill = if theme::af::ACTIVE && !theme::light() { theme::af::STEEL } else { theme::glass_panel(0.12) };
    ui.painter().rect_filled(rect, 10.0, fill);
    if engaged {
        ui.painter().rect_stroke(rect, 10.0, Stroke::new(1.0, app_accent(ui)), StrokeKind::Inside);
    }

    let art = Rect::from_center_size(pos2(rect.left() + 28.0, rect.center().y), vec2(42.0, 42.0));
    let radius = if matches!(card.target, Target::Artist(_)) || card.round { 21 } else { 6 };
    if card.thumbs.is_empty() {
        ui.painter().rect_filled(art, radius, theme::glass_panel(0.10));
        widgets::icon_at(ui, art.center(), glyph, 19.0, theme::text_dim());
    } else {
        widgets::paint_cover_corners(ui, art, &card.thumbs, CornerRadius::same(radius), 128);
    }
    let color = if widgets::active_state(ui, &card.target) == Some(true) { app_accent(ui) } else { theme::text() };
    let x = art.right() + 8.0;
    let width = (rect.right() - x - 8.0).max(0.0);
    let title = widgets::galley_wrapped(ui, &card.title, theme::semibold(13.0), color, width, 2);
    let kind = widgets::galley(ui, kind, theme::regular(10.5), theme::text_dim(), width);
    let y = rect.center().y - (title.size().y + kind.size().y + 2.0) / 2.0;
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let kind_y = y + title.size().y + 2.0;
    painter.galley(pos2(x, y), title, color);
    painter.galley(pos2(x, kind_y), kind, theme::text_dim());
    response.on_hover_text(card.title.as_str()).clicked()
}

fn app_accent(ui: &egui::Ui) -> egui::Color32 {
    if theme::af::ACTIVE { theme::af::SIGNAL } else { ui.visuals().selection.bg_fill }
}
