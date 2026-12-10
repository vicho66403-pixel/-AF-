//! Collections explicitly downloaded by the listener, and the tracks available in each.
use egui::{Color32, Pos2, Rect, RichText, Sense, Ui, Vec2, pos2, vec2};
use crate::downloads::{self, groups::{Group, Key}};
use crate::model::{Track, pick_thumb};
use crate::theme::{self, icon};
use super::{Action, App, Page, pages::{Rows, grid_cell}, widgets};

fn kind_name(group: &Group) -> &str {
    match group.key {
        Key::Album(_) => crate::tr!("ui-album"),
        Key::Playlist(_) => crate::tr!("transfer-playlist"),
    }
}

fn title(group: &Group) -> &str {
    if group.title.is_empty() { kind_name(group) } else { &group.title }
}

fn cover(ui: &Ui, rect: Rect, group: &Group, track: &Track) {
    widgets::paint_cover(ui, rect, &track.thumbs, 12.0, 1.0);
    widgets::paint_remote(ui, &format!("{}{}", crate::images::FILE_COVER, track.id), rect, 12.0,
        Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
    if let Some(art) = pick_thumb(&group.thumbs, rect.width() as u32) {
        widgets::paint_when_ready(ui, &art.url, rect, 12.0, art.square_uv());
    }
}

fn members<'a>(group: &'a Group, rows: &'a Rows, allow_song: bool, clean: bool) -> impl Iterator<Item = &'a Track> {
    group.tracks.iter().filter(move |t| rows.shows(t) && downloads::can_play(t, allow_song, clean))
}

pub(super) fn grid(app: &mut App, ui: &mut Ui, rows: &Rows) {
    let (width, gaps) = grid_cell(ui);
    let (allow_song, clean) = (app.allows_song_versions(), app.hide_explicit);
    let mut shown = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = gaps;
        for group in &app.download_groups {
            let mut eligible = members(group, rows, allow_song, clean);
            let Some(first) = eligible.next() else { continue };
            shown = true;
            let count = eligible.count() + 1;
            let (rect, resp) = ui.allocate_exact_size(vec2(width, width + 50.0), Sense::click());
            let resp = widgets::named(resp, title(group)).on_hover_cursor(egui::CursorIcon::PointingHand);
            if ui.is_rect_visible(rect) {
                let art = Rect::from_min_size(rect.min, Vec2::splat(width));
                cover(ui, art, group, first);
                widgets::text_at(ui, art.left_bottom() + vec2(0.0, 6.0), title(group), theme::semibold(15.0), theme::text(), width);
                let count = crate::tr!("nav-downloaded-album-tracks", count = count);
                let subtitle = format!("{} • {count}", kind_name(group));
                widgets::text_at(ui, art.left_bottom() + vec2(0.0, 27.0), &subtitle, theme::regular(13.0), theme::text_dim(), width);
                widgets::focus_ring(ui, &resp, art, 12.0);
            }
            if resp.clicked() { app.actions.push(Action::Go(Page::DownloadedGroup(group.key.clone()))); }
        }
    });
    if !shown {
        ui.label(crate::tr!("nav-no-downloaded-groups"));
    }
}

pub(super) fn detail(app: &mut App, ui: &mut Ui, key: &Key, now: f64) {
    let Some(group) = app.download_groups.iter().find(|group| &group.key == key) else {
        ui.label(crate::tr!("nav-no-downloaded-groups"));
        return;
    };
    let rows = Rows::new(app, now);
    let tracks: Vec<_> = members(group, &rows, app.allows_song_versions(), app.hide_explicit).collect();
    let Some(first) = tracks.first() else { ui.label(crate::tr!("nav-empty")); return };
    ui.horizontal(|ui| {
        let (art, _) = ui.allocate_exact_size(vec2(84.0, 84.0), Sense::hover());
        cover(ui, art, group, first);
        ui.vertical(|ui| {
            ui.label(RichText::new(title(group)).font(theme::bold(22.0)).color(theme::text()));
            ui.label(RichText::new(crate::tr!("nav-downloaded-album-tracks", count = tracks.len())).color(theme::text_dim()));
        });
    });
    ui.add_space(14.0);
    let ready = app.offline_play_pending.is_none();
    let all = ui.add_enabled_ui(ready, |ui| widgets::pill(ui, crate::tr!("ui-play"), Some(icon::PLAY), true)).inner.clicked();
    ui.add_space(10.0);
    let mut picked = None;
    widgets::visible_rows(ui, tracks.len(), |ui, i| {
        let t = tracks[i];
        let options = rows.opts(&app.liked, t, Some(i + 1), false);
        if ui.add_enabled_ui(ready, |ui| widgets::track_row(ui, t, &options, &mut app.actions)).inner.clicked() { picked = Some(i); }
    });
    if all || picked.is_some() {
        app.check_download_queue(tracks.into_iter().cloned().collect(), picked);
    }
}
