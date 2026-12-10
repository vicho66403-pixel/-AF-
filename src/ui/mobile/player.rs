//! Now playing on a phone: the cover, the song, a seek line and big controls in one
//! column (two on its side). Lyrics can take the cover's place; Up next, Related and
//! Comments come up over the player.

use egui::{Align2, Color32, Event, Id, PointerButton, Pos2, Rect, Sense, TextureHandle, Ui, UiBuilder, Vec2, pos2, vec2};

use super::super::widgets::{self, galley, named};
use super::super::{Action, App, NpTab, Page, Repeat, comments, fmt_end, fmt_time, nowplaying, related, shell};
use crate::model::{Link, Target, Thumb, Track};
use crate::theme::{self, icon};

const HEADER: f32 = 56.0;
const TITLE: f32 = 56.0;
/// The sung line between the cover and the title, on up to two rows.
const SUNG: f32 = 64.0;
const SEEK: f32 = 68.0;
const CONTROLS: f32 = 88.0;
const TABS: f32 = 56.0;
const PLAY: f32 = 72.0;
/// The artists, the times and what's switched off.
const DIM: Color32 = Color32::from_rgb(178, 172, 186);

pub(in super::super) fn body(app: &mut App, ui: &mut Ui, now: f64) {
    let Some(track) = app.current().cloned() else { return };
    let area = ui.max_rect();
    let m = super::margin();
    let target = super::target();
    // Its actions (like, download, share…) are for what's heard: a song version standing
    // in for the music video.
    let heard = app.playing_track().cloned().unwrap_or_else(|| track.clone());
    let video = app.shown_video().cloned();

    let header = Rect::from_min_size(area.min, vec2(area.width(), HEADER));
    let close = Rect::from_min_size(pos2(area.left() + 4.0, header.center().y - target.y / 2.0), target);
    if super::button(ui, close, icon::CHEVRON_DOWN, 24.0, crate::tr!("ui-close-now-playing"), Color32::WHITE).clicked() {
        app.np_open = false;
    }
    let menu = Rect::from_min_size(pos2(area.right() - 4.0 - target.x, header.center().y - target.y / 2.0), target);
    let share = menu.translate(vec2(-target.x, 0.0));
    if super::button(ui, share, ' ', 22.0, crate::tr!("ui-share"), Color32::WHITE).clicked() {
        app.actions.push(Action::Share(crate::model::Target::Song(heard.clone())));
    }
    widgets::share_glyph(ui, share.center(), 22.0, Color32::WHITE);
    let mut menu_ui = ui.new_child(UiBuilder::new().scope_id(egui::Id::unique("np-phone-menu")).max_rect(menu));
    nowplaying::options_menu(app, &mut menu_ui, &heard, !app.no_lyrics(), false);
    let songs_only = app.play_songs && !app.show_video && track.stands_for.is_none();
    if app.look().now_playing.show_video_switch && !app.jam.active() && (track.has_video() || (!songs_only && (app.playing_as().is_some() || app.song_video().is_some()))) {
        // As far in from the left as the two buttons on the right, so it stays centred.
        let middle = header.shrink2(vec2(2.0 * target.x + 8.0, 0.0));
        let mut switch_ui = ui.new_child(UiBuilder::new().scope_id(egui::Id::unique("np-phone-switch")).max_rect(middle));
        nowplaying::song_video_switch(app, &mut switch_ui, middle);
    }

    let under = Rect::from_min_max(pos2(area.left(), header.bottom()), area.max);
    // On its side the cover goes to the left of everything else.
    let sideways = under.width() > under.height();
    // Timed lyrics get their line, where the screen has the height for them and a cover.
    let preview_room = !sideways && video.is_none() && under.height() > SUNG + TITLE + SEEK + CONTROLS + TABS + 200.0;
    let preview_shown = preview_room && timed(app, &heard).is_some();
    let preview_progress = theme::anim_bool_soft(ui.ctx(), "np-phone-sung-space", preview_shown, 0.34);
    let sung = if preview_room { SUNG * preview_progress } else { 0.0 };
    let rest = sung + TITLE + SEEK + CONTROLS + TABS;
    let (art_room, column) = if sideways {
        let split = under.left() + under.width() * 0.45;
        (under.with_max_x(split), under.with_min_x(split))
    } else {
        let split = (under.bottom() - rest - 8.0).max(under.top() + 120.0);
        (under.with_max_y(split), under.with_min_y(split))
    };
    let lyrics = app.np_tab == NpTab::Lyrics;
    let mix = theme::anim_bool_soft(ui.ctx(), "np-phone-inline-lyrics", lyrics, 0.4);
    let stage_clip = art_room.intersect(ui.clip_rect());
    let mut stage = ui.new_child(UiBuilder::new().id_salt("np-phone-stage").max_rect(art_room));
    stage.set_clip_rect(stage_clip);
    stage.set_opacity(1.0 - mix);
    let mut release = None;
    if mix < 1.0 {
        if let Some(video) = &video {
            app.mobile.cover_drag = None;
            app.mobile.cover_slide = None;
            app.drop_cover_clip(now);
            if lyrics {
                stage.disable();
                stage.set_opacity(1.0 - mix);
            }
            let picture = art_room.shrink2(vec2(if sideways { 8.0 } else { 0.0 }, 8.0));
            // On a phone the video's own side panels are handled by the sheet below.
            let tab = std::mem::replace(&mut app.np_tab, NpTab::Art);
            nowplaying::video_stage(app, &mut stage, picture, video);
            if app.np_tab == NpTab::Art {
                app.np_tab = tab;
            }
        } else {
            if app.video.take().is_some() {
                app.video_frame = None;
                app.glow = None;
                app.restore_art();
            }
            let side = (art_room.width() - 2.0 * m).min(art_room.height() - 16.0).max(1.0);
            let art = Rect::from_center_size(art_room.center(), Vec2::splat(side));
            release = cover(app, &mut stage, art, mix, &track, now);
        }
    }
    if mix > 0.0 {
        let rect = art_room.shrink2(vec2(m, 8.0)).translate(vec2(0.0, 12.0 * (1.0 - mix)));
        let mut panel = ui.new_child(UiBuilder::new().id_salt("np-phone-inline-lyrics").max_rect(rect));
        panel.set_clip_rect(stage_clip.intersect(rect));
        if !lyrics {
            panel.disable();
        }
        panel.set_opacity(mix);
        nowplaying::lyrics_panel(app, &mut panel, rect, now, true);
    }

    // Centred in the column when it's beside the cover.
    let top = column.top() + ((column.height() - rest) / 2.0).max(0.0);
    let row = |y: f32, h: f32| Rect::from_min_size(pos2(column.left() + m, y), vec2(column.width() - 2.0 * m, h));
    if sung > 0.0 && mix < 1.0 {
        let rect = row(top, sung);
        let mut preview = ui.new_child(UiBuilder::new().id_salt("np-phone-sung-line").max_rect(rect));
        if lyrics {
            preview.disable();
        }
        preview.set_opacity(1.0 - mix);
        sung_line(app, &mut preview, rect, &heard);
    }
    let top = top + sung;
    title(app, ui, row(top, TITLE), &track, &heard);
    seek(app, ui, row(top + TITLE, SEEK), &track);
    controls(app, ui, row(top + TITLE + SEEK, CONTROLS));
    tabs(app, ui, row(top + TITLE + SEEK + CONTROLS, TABS));
    sheet(app, ui, area, now);
    if let Some(release) = release {
        let generation = app.generation;
        if release.advance {
            app.next();
        }
        if !theme::anim_off() && release.offset > 0.0 {
            app.mobile.cover_slide = Some(CoverSlide {
                started: now,
                generation: app.generation,
                offset: release.offset,
                outgoing: (app.generation != generation).then(|| CoverImage { thumbs: track.thumbs, clip: release.clip }),
            });
        }
        ui.ctx().request_repaint();
    }
}

pub(super) struct CoverDrag {
    origin: Pos2,
    generation: u64,
    offset: f32,
}

pub(super) struct CoverSlide {
    started: f64,
    generation: u64,
    offset: f32,
    outgoing: Option<CoverImage>,
}

struct CoverImage {
    thumbs: Vec<Thumb>,
    clip: Option<(TextureHandle, f32)>,
}

struct CoverRelease {
    advance: bool,
    offset: f32,
    clip: Option<(TextureHandle, f32)>,
}

pub(in super::super) fn cover_swipe_id() -> Id {
    Id::unique("np-phone-cover-swipe")
}

fn rightward(delta: Vec2) -> bool {
    delta.x > 0.0 && delta.x >= 1.5 * delta.y.abs()
}

fn swipe_advances(delta: Vec2, width: f32) -> bool {
    rightward(delta) && delta.x >= (width * 0.2).clamp(44.0, 88.0)
}

fn cover(app: &mut App, ui: &mut Ui, art: Rect, mix: f32, track: &Track, now: f64) -> Option<CoverRelease> {
    let stage = ui.max_rect();
    let travel = stage.right() - art.left() + 16.0;
    let duration = f64::from(0.42 * theme::speed());
    let generation = app.generation;
    if app.mobile.cover_slide.as_ref().is_some_and(|slide| {
        slide.generation != generation || now - slide.started >= duration || theme::anim_off()
    }) {
        app.mobile.cover_slide = None;
    }
    let mut released = None;
    let mut shift = 0.0;
    if app.np_tab == NpTab::Art && app.mobile.cover_slide.is_none() && !app.queue.slowdown {
        let response = ui.interact(stage, cover_swipe_id(), Sense::drag());
        if response.drag_started_by(PointerButton::Primary)
            && let Some(origin) = ui.input(|i| i.pointer.press_origin())
        {
            app.mobile.cover_drag = Some(CoverDrag { origin, generation, offset: 0.0 });
        }
        if let Some(mut drag) = app.mobile.cover_drag.take().filter(|drag| drag.generation == generation) {
            if response.dragged_by(PointerButton::Primary) {
                let delta = response.interact_pointer_pos().map_or(Vec2::ZERO, |pos| pos - drag.origin);
                drag.offset = if rightward(delta) { delta.x.min(travel) } else { 0.0 };
                shift = drag.offset;
                app.mobile.cover_drag = Some(drag);
            } else {
                let end = ui.input(|i| i.events.iter().rev().find_map(|event| match event {
                    Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, .. } => Some(*pos),
                    _ => None,
                }));
                let delta = end.map_or(Vec2::ZERO, |pos| pos - drag.origin);
                let advance = response.drag_stopped_by(PointerButton::Primary) && swipe_advances(delta, art.width());
                shift = if advance { delta.x.min(travel) } else { drag.offset };
                released = Some(advance);
            }
        }
    } else {
        app.mobile.cover_drag = None;
    }

    if let Some(slide) = &app.mobile.cover_slide {
        let progress = theme::ease_out(((now - slide.started) / duration) as f32);
        if let Some(outgoing) = &slide.outgoing {
            let dx = egui::lerp(slide.offset..=travel, progress);
            paint_art(ui, art.translate(vec2(dx, 0.0)), &outgoing.thumbs, outgoing.clip.as_ref(), art.width());
            shift = dx - travel;
        } else {
            shift = egui::lerp(slide.offset..=0.0, progress);
        }
        ui.ctx().request_repaint();
    }
    let px = (art.width() * ui.ctx().pixels_per_point()) as u32;
    let clip = nowplaying::cover_clip(app, ui.ctx(), track, px, now);
    let shown = Rect::from_center_size(art.center() + vec2(shift, 0.0), art.size() * (1.0 - 0.04 * mix));
    paint_art(ui, shown, &track.thumbs, clip.as_ref(), art.width());

    released.map(|advance| CoverRelease { advance, offset: shift, clip })
}

fn paint_art(ui: &Ui, art: Rect, thumbs: &[Thumb], clip: Option<&(TextureHandle, f32)>, width: f32) {
    let radius = theme::card_radius() + 4.0;
    widgets::soft_shadow(ui, art.translate(vec2(0.0, 12.0)), radius, 32.0, 0.45);
    let px = (width * ui.ctx().pixels_per_point()) as u32;
    widgets::paint_cover_px(ui, art, thumbs, radius, 1.0, px);
    if let Some((tex, shown)) = clip {
        egui::Image::from_texture(tex).corner_radius(radius as u8).tint(Color32::WHITE.gamma_multiply(*shown)).paint_at(ui, art);
    }
}

/// `heard`'s lyrics, if they're in and timed.
fn timed<'a>(app: &'a App, heard: &crate::model::Track) -> Option<&'a crate::lyrics::Lyrics> {
    let (id, set) = app.lyrics.as_ref().filter(|(id, _)| *id == heard.id)?;
    app.lyric_prefs.choose(id, set).and_then(|p| set.get(p)).filter(|l| l.sync != crate::lyrics::Sync::None && l.lines.iter().any(sings))
}

fn sings(line: &crate::lyrics::Line) -> bool {
    !line.instrumental && !line.text.trim().is_empty()
}

/// How much of `line` has been sung at `t` ms, from 0 to 1: by its words where they're
/// timed, else evenly over the line's own time.
fn sung_part(line: &crate::lyrics::Line, t: i32) -> f32 {
    let through = |start: i32, dur: i32| if dur > 0 { ((t - start) as f32 / dur as f32).clamp(0.0, 1.0) } else if t >= start { 1.0 } else { 0.0 };
    let (mut sung, mut all) = (0.0, 0.0);
    // Backing vocals aren't in the line's text.
    for part in line.parts.iter().filter(|p| !p.bg) {
        let letters = part.text.chars().count() as f32;
        sung += letters * through(part.start, part.dur);
        all += letters;
    }
    if all > 0.0 { sung / all } else { through(line.start, line.dur) }
}

/// The side a duet's singer is on: the second and third on the right, both together in the
/// middle.
fn singer_side(agent: Option<&str>) -> egui::Align {
    match agent {
        Some("v2" | "v3") => egui::Align::Max,
        Some("v1000") => egui::Align::Center,
        _ => egui::Align::Min,
    }
}

/// The line being sung, turning white as the artist sings it, and giving way to the next:
/// the words as sung, with no translation. A tap opens the whole lyrics.
fn sung_line(app: &mut App, ui: &mut Ui, r: Rect, heard: &crate::model::Track) {
    let Some(lyrics) = timed(app, heard) else { return };
    // What's audible, on the listener's timing, as the lyrics panel has it.
    let pos = app.audio.status.position_smooth().as_secs_f64() - app.audio.status.lyric_latency().as_secs_f64();
    let t = ((pos - app.lyric_prefs.offset(&heard.id, lyrics.provider, lyrics.sync == crate::lyrics::Sync::Word)) * 1000.0) as i32;
    let lines: Vec<_> = lyrics.lines.iter().filter(|l| sings(l)).collect();
    // Before the first, the first one waits, unlit.
    let current = lines.iter().take_while(|l| l.start <= t).count().saturating_sub(1);
    let line = lines[current];
    let part = sung_part(line, t);

    // A new line comes up into place.
    let at = ui.ctx().animate_value_with_time(egui::Id::unique(("np-phone-sung", &heard.id)), current as f32, 0.25 * theme::speed());
    let away = (current as f32 - at).clamp(-1.0, 1.0);
    let shown = 1.0 - away.abs();

    let unsung = Color32::WHITE.gamma_multiply(0.38 * shown);
    let mut job = egui::text::LayoutJob::single_section(line.text.trim().to_owned(), egui::TextFormat::simple(theme::bold(20.0), unsung));
    job.wrap.max_width = r.width();
    job.wrap.max_rows = 2;
    // In a duet each singer keeps a side, as in the lyrics panel.
    job.halign = singer_side(line.agent.as_deref());
    let x = match job.halign {
        egui::Align::Min => r.left(),
        egui::Align::Center => r.center().x,
        egui::Align::Max => r.right(),
    };
    let words = ui.painter().layout_job(job);
    let origin = pos2(x, r.center().y - words.size().y / 2.0 + away * 16.0);
    let clip = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    clip.galley(origin, words.clone(), unsung);
    // The sung letters over them in white, row by row.
    let mut left = part * words.rows.iter().map(|row| row.glyphs.len()).sum::<usize>() as f32;
    for row in &words.rows {
        if left <= 0.0 {
            break;
        }
        let to = match row.glyphs.get(left as usize) {
            Some(glyph) => glyph.pos.x + glyph.advance_width * left.fract(),
            None => row.size.x,
        };
        let lit = row.rect().translate(origin.to_vec2());
        let lit = lit.with_max_x(lit.left() + to);
        clip.with_clip_rect(lit.intersect(clip.clip_rect())).galley_with_override_text_color(origin, words.clone(), Color32::WHITE.gamma_multiply(shown));
        left -= row.glyphs.len() as f32;
    }
    // Smooth while a line fills.
    if app.playing() && t >= line.start && part < 1.0 {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(8));
    }
    if named(ui.interact(r, ui.scope_id().with("np-phone-sung"), Sense::click()), crate::tr!("settings-lyrics")).clicked() {
        app.np_tab = NpTab::Lyrics;
    }
}

/// The song (a tap on its name opens the album) and who it's by (a tap on a name opens
/// that artist), the button that saves it to a playlist, and its heart.
fn title(app: &mut App, ui: &mut Ui, r: Rect, track: &crate::model::Track, heard: &crate::model::Track) {
    let target = super::target();
    let heart = Rect::from_min_size(pos2(r.right() - target.x + 8.0, r.center().y - target.y / 2.0), target);
    let liked = app.heard_liked();
    let (name, color) = if liked { (crate::tr!("ui-unlike"), app.accent_color()) } else { (crate::tr!("ui-like-song"), Color32::WHITE) };
    if super::button(ui, heart, icon::HEART, 24.0, name, color).clicked()
        && let Some(action) = app.heard_like_action(!liked)
    {
        app.actions.push(action);
    }
    let add = heart.translate(vec2(-target.x, 0.0));
    if super::button(ui, add, icon::LIST_PLUS, 24.0, crate::tr!("ui-add-playlist"), Color32::WHITE).clicked() {
        app.actions.push(Action::AddToPlaylist(vec![heard.clone()]));
    }
    let room = add.left() - 4.0 - r.left();
    widgets::title_at(ui, pos2(r.left(), r.top() + 4.0), &track.title, track.explicit, theme::bold(20.0), Color32::WHITE, room);
    // The two lines share the row's height between their taps.
    let split = r.top() + 28.0;
    if let Some(album) = &track.album
        && let Some(id) = &album.id
    {
        let tap = Rect::from_min_max(pos2(r.left(), r.top() - 12.0), pos2(r.left() + room, split));
        if named(ui.interact(tap, ui.scope_id().with("np-phone-album"), Sense::click()), &album.name).clicked() {
            app.actions.push(Action::Open(crate::model::Target::Album(id.clone())));
        }
    }
    let artists = if track.artists.is_empty() { &heard.artists } else { &track.artists };
    let tap = Rect::from_min_max(pos2(r.left(), split), pos2(r.left() + room.max(1.0), r.bottom()));
    artist_menu(ui, tap, artists, &mut app.actions);
}

fn artist_menu(ui: &mut Ui, tap: Rect, artists: &[Link], actions: &mut Vec<Action>) {
    let Some(first) = artists.first() else { return };
    let open = |artist: &Link| match &artist.id {
        Some(id) => Action::Open(Target::Artist(id.clone())),
        None => Action::Go(Page::Search(artist.name.clone())),
    };
    let text = artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ");
    let response = named(ui.interact(tap, ui.scope_id().with("np-phone-artists"), Sense::click()), &text)
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let (line, _) = widgets::text_at_elided(ui, tap.left_top() + vec2(0.0, 4.0), &text,
        theme::regular(15.0), DIM, (tap.width() - 19.0).max(1.0));
    widgets::icon_at(ui, pos2(line.right() + 10.0, line.center().y),
        if artists.len() == 1 { icon::CHEVRON_RIGHT } else { icon::CHEVRON_DOWN }, 14.0, DIM);
    if artists.len() == 1 {
        if response.clicked() { actions.push(open(first)); }
    } else {
        widgets::menu_popup(&response).show(|ui| {
            widgets::menu_body(ui, 180.0);
            for artist in artists {
                if widgets::menu_action(ui, Some(icon::USER), &artist.name) {
                    actions.push(open(artist));
                }
            }
        });
    }
}

fn seek(app: &mut App, ui: &mut Ui, r: Rect, track: &crate::model::Track) {
    let (pos, total) = nowplaying::song_times(app, track);
    let hit = Rect::from_min_size(r.min, vec2(r.width(), super::target().y));
    nowplaying::seek_line(app, ui, hit, ui.scope_id().with("np-phone-seek"), (pos, total), if theme::af::ACTIVE { theme::af::SIGNAL } else { Color32::WHITE });
    let y = hit.bottom() + 2.0;
    widgets::time_at(ui, pos2(r.left(), y), Align2::LEFT_CENTER, &fmt_time(pos as u32), theme::regular(13.0), DIM);
    widgets::time_at(ui, pos2(r.right(), y), Align2::RIGHT_CENTER, &fmt_end(pos, total, app.time_left), theme::regular(13.0), DIM);
}

/// Shuffle, previous, play, next and repeat.
fn controls(app: &mut App, ui: &mut Ui, r: Rect) {
    let target = super::target();
    let c = r.center();
    // As far apart as the width allows, up to a comfortable reach.
    let step = ((r.width() - target.x) / 2.0).min(144.0);
    let slot = |dx: f32| Rect::from_center_size(pos2(c.x + dx, c.y), target);
    let accent = app.control_accent();
    let on = |on: bool| if on { accent } else { DIM };
    if super::button(ui, slot(-step), icon::SHUFFLE, 22.0, crate::tr!("ui-shuffle"), on(app.queue.shuffled())).clicked() {
        app.toggle_shuffle();
    }
    if super::button(ui, slot(-step / 2.0 - 8.0), icon::SKIP_BACK, 30.0, crate::tr!("ui-previous"), Color32::WHITE).clicked() {
        app.prev();
    }
    if super::button(ui, slot(step / 2.0 + 8.0), icon::SKIP_FORWARD, 30.0, crate::tr!("ui-next"), Color32::WHITE).clicked() {
        app.next();
    }
    let (glyph, repeating) = match app.queue.repeat {
        Repeat::Off => (icon::REPEAT, false),
        Repeat::All => (icon::REPEAT, true),
        Repeat::One => (icon::REPEAT_1, true),
    };
    if super::button(ui, slot(step), glyph, 22.0, crate::tr!("ui-repeat"), on(repeating)).clicked() {
        app.queue.repeat = app.queue.repeat.next();
    }
    let playing = app.playing();
    let play = Rect::from_center_size(c, Vec2::splat(PLAY));
    let label = if playing { crate::tr!("ui-pause") } else { crate::tr!("ui-play") };
    let resp = named(ui.interact(play, ui.scope_id().with("np-phone-play"), Sense::click()), label);
    let shrink = 1.0 - 0.07 * theme::anim_bool_soft(ui.ctx(), resp.id.with("press"), resp.is_pointer_button_down_on(), 0.18);
    let face = Rect::from_center_size(c, Vec2::splat(PLAY * shrink));
    let fill = if theme::af::ACTIVE { theme::af::SIGNAL } else { Color32::WHITE };
    ui.painter().circle_filled(face.center(), face.width() * 0.5, fill);
    widgets::play_pause_glyph(ui, c, 13.0, theme::af::COAL, playing || app.buffering);
    if resp.clicked() {
        app.toggle();
    }
}

/// The panels there are to bring up.
fn panels(app: &App) -> impl Iterator<Item = (NpTab, &'static str)> {
    let comments = app.show_comments.then(|| (NpTab::Comments, crate::tr!("player-comments")));
    [(NpTab::UpNext, crate::tr!("ui-up-next")), (NpTab::Lyrics, crate::tr!("settings-lyrics")), (NpTab::Related, crate::tr!("player-related"))].into_iter().chain(comments)
}

/// A row of the panels' names, `picked` underlined; the one tapped.
fn tab_row(app: &App, ui: &mut Ui, r: Rect, salt: &str, picked: NpTab) -> Option<NpTab> {
    let all: Vec<_> = panels(app).collect();
    let w = r.width() / all.len() as f32;
    let mut tapped = None;
    for (i, (tab, label)) in all.into_iter().enumerate() {
        let slot = Rect::from_min_size(pos2(r.left() + w * i as f32, r.top()), vec2(w, r.height()));
        let on = tab == picked;
        let off = !on && tab == NpTab::Lyrics && app.no_lyrics();
        let resp = named(ui.interact(slot, ui.scope_id().with((salt, i)), Sense::click()), label);
        let selected = theme::anim_bool_soft(ui.ctx(), resp.id.with("selected"), on, 0.28);
        let color = if off { DIM.gamma_multiply(0.45) } else { theme::lerp_color(DIM, Color32::WHITE, selected) };
        let text = galley(ui, label, theme::semibold(14.0), color, w - 4.0);
        let at = slot.center() - text.size() / 2.0;
        if selected > 0.0 {
            let half = text.size().x * 0.5 * selected;
            let center = slot.center().x;
            ui.painter().hline(egui::Rangef::new(center - half, center + half), at.y + text.size().y + 6.0, egui::Stroke::new(2.0, Color32::WHITE.gamma_multiply(selected)));
        }
        ui.painter().galley(at, text, color);
        if resp.clicked() && !off {
            tapped = Some(tab);
        }
    }
    tapped
}

fn tabs(app: &mut App, ui: &mut Ui, r: Rect) {
    let picked = if app.np_tab == NpTab::Lyrics { NpTab::Lyrics } else { NpTab::Art };
    if let Some(tab) = tab_row(app, ui, r, "np-phone-tab", picked) {
        app.np_tab = if tab == picked { NpTab::Art } else { tab };
        app.mobile.sheet_tall = false;
    }
}

/// The open panel, over the lower part of the player or, dragged up, all but its top. Its
/// handle drags it taller, back, or away; a tap above it closes it.
fn sheet(app: &mut App, ui: &mut Ui, area: Rect, now: f64) {
    let ctx = ui.ctx().clone();
    let open = matches!(app.np_tab, NpTab::UpNext | NpTab::Related | NpTab::Comments);
    if open {
        app.mobile.last_panel = app.np_tab;
    }
    // On its side the screen is too short for half of it to be any use.
    let tall = app.mobile.sheet_tall || area.width() > area.height();
    let wanted = if !open { 0.0 } else if tall { area.height() - 12.0 } else { area.height() * 0.6 };
    // How far the finger has taken it: the sheet goes along, never quite out from under it.
    let way = egui::Id::unique("np-phone-sheet-way");
    let held = ctx.data(|d| d.get_temp::<f32>(way)).filter(|_| open);
    let (wanted, time) = match held {
        Some(moved) => ((wanted - moved).clamp(80.0, area.height() - 12.0), 0.0),
        None => (wanted, 0.22 * theme::speed()),
    };
    let height = ctx.animate_value_with_time(egui::Id::unique("np-phone-sheet"), wanted, time);
    if height <= 1.0 {
        return;
    }
    if (height - wanted).abs() > 0.5 {
        ctx.request_repaint();
    }
    let sheet = Rect::from_min_max(pos2(area.left(), area.bottom() - height), area.max);
    let above = area.with_max_y(sheet.top());
    ui.painter().rect_filled(above, 0.0, theme::shade(0.5 * (height / (area.height() * 0.6)).min(1.0)));
    let id = ui.scope_id().with("np-sheet");
    if ui.interact(above, id.with("above"), Sense::click_and_drag()).clicked() {
        app.np_tab = NpTab::Art;
    }
    // Glass over the player: the cover and its colours show through, blurred. The blur
    // goes past the bottom edge, whose corners aren't round.
    super::blur(ui.painter(), sheet.with_max_y(sheet.bottom() + 18.0), 18.0, 1.0);
    ui.painter().rect_filled(sheet, egui::CornerRadius { nw: 18, ne: 18, sw: 0, se: 0 }, super::tint(&ctx, false));
    // Swallows what lands between its widgets, which would reach the player under it.
    ui.interact(sheet, id.with("back"), Sense::click_and_drag());

    let handle = Rect::from_min_size(sheet.min, vec2(sheet.width(), 24.0));
    ui.painter().rect_filled(Rect::from_center_size(handle.center(), vec2(40.0, 4.0)), 2.0, DIM.gamma_multiply(0.6));
    // The tabs under the handle drag the sheet too; their own taps are on top of this.
    let header = Rect::from_min_max(pos2(sheet.left(), sheet.top() - 18.0), pos2(sheet.right(), handle.bottom() + super::target().y));
    let drag = named(ui.interact(header, id.with("handle"), Sense::click_and_drag()), crate::tr!("nav-resize-panel"));
    if drag.clicked() {
        app.mobile.sheet_tall = !app.mobile.sheet_tall;
    }
    // Added up here: the whole way isn't told any more on the frame the finger lifts.
    if drag.drag_started() {
        ctx.data_mut(|d| d.insert_temp(way, 0.0_f32));
    }
    if drag.dragged() {
        let step = if drag.drag_started() { drag.total_drag_delta().unwrap_or_default().y } else { drag.drag_delta().y };
        ctx.data_mut(|d| *d.get_temp_mut_or_default::<f32>(way) += step);
    }
    if drag.drag_stopped() {
        let moved = ctx.data_mut(|d| d.remove_temp::<f32>(way)).unwrap_or_default();
        // Down puts it away, up brings it to the whole screen.
        if moved < -30.0 {
            app.mobile.sheet_tall = true;
        } else if moved > 50.0 {
            app.np_tab = NpTab::Art;
        }
        ctx.request_repaint();
    }
    let showing = if open { app.np_tab } else { app.mobile.last_panel };
    let names = Rect::from_min_size(pos2(sheet.left(), handle.bottom()), vec2(sheet.width(), super::target().y));
    if let Some(tab) = tab_row(app, ui, names, "np-sheet-tab", showing).filter(|_| open) {
        app.np_tab = tab;
    }
    let inner = Rect::from_min_max(pos2(sheet.left() + super::margin(), names.bottom() + 8.0), pos2(sheet.right() - super::margin(), sheet.bottom()));
    if inner.height() < 40.0 {
        return;
    }
    let mut child = ui.new_child(UiBuilder::new().scope_id(egui::Id::unique(("np-sheet-body", showing as u8))).max_rect(inner));
    child.set_clip_rect(inner.intersect(ui.clip_rect()));
    match showing {
        NpTab::Related => related::panel(app, &mut child, now),
        NpTab::Comments => comments::panel(app, &mut child),
        _ => shell::queue_list(app, &mut child, "np-phone"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::{Line, Part};

    #[test]
    fn cover_swipe_advances_only_far_enough_to_the_right() {
        assert!(swipe_advances(vec2(80.0, 10.0), 320.0));
        assert!(!swipe_advances(vec2(-80.0, 10.0), 320.0));
        assert!(!swipe_advances(vec2(80.0, 70.0), 320.0));
        assert!(!swipe_advances(vec2(40.0, 0.0), 320.0));
    }

    #[test]
    fn a_line_fills_by_its_words_or_over_its_time() {
        let line = Line { start: 1000, dur: 2000, text: "ab cdef".into(), ..Line::default() };
        assert_eq!((sung_part(&line, 500), sung_part(&line, 2000), sung_part(&line, 9000)), (0.0, 0.5, 1.0));
        let part = |start, text: &str, bg| Part { start, dur: 500, text: text.into(), bg };
        let words = Line { parts: vec![part(1000, "ab ", false), part(2000, "cde", false), part(1000, "(ooh)", true)], ..line };
        assert_eq!((sung_part(&words, 1500), sung_part(&words, 2250), sung_part(&words, 2500)), (0.5, 0.75, 1.0));
    }
}
