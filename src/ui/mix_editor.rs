//! Playlists' transition editor. Changes stay in the overlay until Save.
use std::collections::HashMap;
use std::sync::{Arc, atomic::{AtomicU64, Ordering}};
use std::time::{Duration, Instant};

use egui::{Color32, Pos2, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};

use crate::audio::AudioCmd;
use crate::backend::Req;
use crate::mix::{self, Clip, Curve, Effect, Eq, Mode, SavedTransition, Transition, CLIP_MS};
use crate::model::Track;
use crate::theme::{self, icon};

use super::{App, widgets};

const OUTGOING: Color32 = Color32::from_rgb(250, 169, 119);
const INCOMING: Color32 = Color32::from_rgb(154, 212, 212);
const OVERLAP: Color32 = if theme::af::ACTIVE { theme::af::SIGNAL } else { Color32::from_rgb(177, 161, 243) };

type ClipKey = (String, bool);

pub(super) struct Editor {
    id: String,
    title: String,
    tracks: Vec<Track>,
    selected: usize,
    enabled: bool,
    edits: Vec<SavedTransition>,
    clips: HashMap<ClipKey, Option<Arc<Clip>>>,
    pending: Option<(u64, ClipKey)>,
    audition: Option<(Instant, Option<u64>)>,
}

impl Editor {
    fn pairs(&self) -> usize { self.tracks.len() - 1 }

    fn pair(&self) -> (&Track, &Track) { (&self.tracks[self.selected], &self.tracks[self.selected + 1]) }

    fn current(&self) -> Option<Transition> {
        let (a, b) = self.pair();
        self.edits.iter().find(|e| e.from == a.id && e.to == b.id).map(|e| e.transition)
    }

    fn change(&mut self, selected: Transition) {
        let (a, b) = self.pair();
        let (from, to) = (a.id.clone(), b.id.clone());
        self.edits.retain(|e| e.from != from || e.to != to);
        self.edits.push(SavedTransition { playlist: self.id.clone(), from, to, transition: selected });
        self.enabled = true;
    }

    fn reset(&mut self) {
        let (from, to) = self.pair();
        let (from, to) = (from.id.clone(), to.id.clone());
        self.edits.retain(|e| e.from != from || e.to != to);
    }

    fn clips(&self) -> (Option<&Clip>, Option<&Clip>) {
        let (from, to) = self.pair();
        let get = |id, outgoing| self.clips.get(&(id, outgoing)).and_then(Option::as_deref);
        (get(from.id.clone(), true), get(to.id.clone(), false))
    }

    fn select(&mut self, selected: usize) {
        self.selected = selected;
        let (a, b) = self.pair();
        let keys = [(a.id.clone(), true), (b.id.clone(), false)];
        self.clips.retain(|key, _| keys.contains(key));
    }

    fn request(&mut self, app: &App) {
        static TICKET: AtomicU64 = AtomicU64::new(0);
        if self.pending.is_some() { return; }
        let (a, b) = self.pair();
        let next = [(a, true), (b, false)].into_iter().find_map(|(track, outgoing)| {
            let key = (track.id.clone(), outgoing);
            (!self.clips.contains_key(&key)).then(|| (track.clone(), key))
        });
        if let Some((track, key)) = next {
            let ticket = TICKET.fetch_add(1, Ordering::Relaxed);
            let song_of = app.song_of(&track);
            app.backend.request(Req::AnalyzeMix { ticket, track, song_of, outgoing: key.1 });
            self.pending = Some((ticket, key));
        }
    }

    pub(super) fn analyzed(&mut self, ticket: u64, id: String, outgoing: bool, clip: Option<Arc<Clip>>) {
        let key = (id, outgoing);
        if self.pending.as_ref().is_some_and(|p| p.0 == ticket && p.1 == key) {
            self.pending = None;
            let (from, to) = self.pair();
            if key.0.as_str() == if outgoing { from.id.as_str() } else { to.id.as_str() } {
                self.clips.insert(key, clip);
            }
        }
    }
}

pub(super) fn open(app: &mut App, id: String) {
    let Some(playlist) = app.opened(&id) else { return };
    let tracks: Vec<_> = playlist.c.tracks.iter().filter(|track| !app.hide_explicit || !track.explicit).cloned().collect();
    if tracks.len() < 2 { return; }
    app.mix_editor = Some(Editor {
        title: playlist.c.title.clone(),
        enabled: app.mixed_playlists.contains(&id),
        edits: app.saved_transitions.iter().filter(|t| t.playlist == id).cloned().collect(),
        id, tracks, selected: 0, clips: HashMap::new(), pending: None, audition: None,
    });
}

#[derive(Default)]
struct Commands {
    close: bool,
    save: bool,
    audition: bool,
    reset: bool,
    retry: bool,
}

pub(super) fn show(app: &mut App, ctx: &egui::Context) {
    let Some(mut editor) = app.mix_editor.take() else { return };
    let modal_id = egui::Id::unique("playlist-mix-editor");
    widgets::modal_extras(ctx, modal_id);
    let playing = app.audio.status.mix_previewing.load(Ordering::Relaxed);
    let mut commands = Commands::default();
    let mut selected = editor.selected;
    let mut enabled = editor.enabled;
    let current = editor.current();
    let (from, to) = editor.pair();
    let (tail, head) = editor.clips();
    let from_ms = clip_duration(tail, from);
    let to_ms = clip_duration(head, to);
    let automatic = mix::automatic(tail, head);
    let (mut plan, mut manual) = (current.unwrap_or(automatic).bounded(from_ms, to_ms), current.is_some());
    let area = egui::Modal::default_area(modal_id)
        .anchor(egui::Align2::CENTER_TOP, vec2(0.0, 8.0))
        .constrain_to(ctx.content_rect().shrink(6.0));
    let modal = egui::Modal::new(modal_id)
        .area(area)
        .frame(super::notes::surface().inner_margin(12))
        .backdrop_color(theme::shade(0.74))
        .show(ctx, |ui| {
            let width = (ctx.content_rect().width() - 44.0).clamp(170.0, 630.0);
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 9.0;
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(theme::af::heading(tr!("mix-editor-title"), theme::bold(23.0)));
                    widgets::text_at(ui, ui.cursor().min, &editor.title, theme::regular(13.0), theme::text_dim(), width - 74.0);
                    ui.add_space(17.0);
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    commands.close = widgets::icon_button(ui, icon::X, 19.0, tr!("ui-close"), false).clicked();
                });
            });
            let room = (ctx.content_rect().height() - 178.0).max(100.0);
            egui::ScrollArea::vertical().max_height(room).auto_shrink([false, true]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                selector(ui, &editor, &mut selected);
                let mut changed = timeline(ui, from, to, tail, head, [from_ms, to_ms], &mut plan);
                if tail.is_none() || head.is_none() {
                    if editor.clips.values().any(Option::is_none) {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(tr!("mix-editor-no-wave")).size(12.0).color(theme::text_dim()));
                            commands.retry = ui.small_button(tr!("mix-editor-retry")).clicked();
                        });
                    } else {
                        ui.horizontal(|ui| {
                            ui.add(egui::Spinner::new().size(13.0));
                            ui.label(RichText::new(tr!("mix-editor-analyzing")).size(12.0).color(theme::text_dim()));
                        });
                    }
                }
                ui.horizontal(|ui| {
                    ui.label(theme::af::heading(tr!("mix-editor-mode"), theme::bold(16.0)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add_sized(vec2(90.0, 36.0), egui::Button::selectable(!manual, tr!("mix-editor-auto"))).clicked() {
                            commands.reset = true;
                            plan = automatic.bounded(from_ms, to_ms);
                            manual = false;
                            enabled = true;
                        }
                    });
                });
                if let Some(mode) = modes(ui, manual.then_some(plan.mode)) {
                    plan = mode.apply(plan).bounded(from_ms, to_ms);
                    changed = true;
                }
                ui.collapsing(tr!("mix-editor-adjust"), |ui| {
                    changed |= advanced(ui, &mut plan, from_ms, to_ms);
                });
                ui.checkbox(&mut enabled, tr!("mix-editor-enable"));
                if changed {
                    manual = true;
                    enabled = true;
                    commands.reset = false;
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                let audition = ui.add_enabled_ui(playing || (!app.jam.active() && !app.buffering && tail.is_some() && head.is_some()), |ui| {
                    widgets::pill(ui, if playing { tr!("mix-editor-stop") } else { tr!("mix-editor-preview") },
                        Some(if playing { icon::PAUSE } else { icon::PLAY }), false).clicked()
                });
                commands.audition = audition.inner;
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    commands.save = widgets::pill(ui, tr!("mix-editor-save"), None, true).clicked();
                });
            });
        });

    if commands.close || modal.should_close() {
        stop_audition(app, &mut editor);
        return;
    }
    editor.enabled = enabled;
    if commands.reset {
        editor.reset();
    } else if manual && (current.is_none() || current != Some(plan)) {
        editor.change(plan.bounded(from_ms, to_ms));
        editor.enabled = enabled;
    }
    if commands.save {
        stop_audition(app, &mut editor);
        app.saved_transitions.retain(|saved| saved.playlist != editor.id);
        app.saved_transitions.extend(editor.edits);
        if editor.enabled { app.mixed_playlists.insert(editor.id); }
        else { app.mixed_playlists.remove(&editor.id); }
        app.set_crossfade();
        return;
    }
    if selected != editor.selected {
        stop_audition(app, &mut editor);
        editor.select(selected);
    } else if commands.audition {
        if editor.audition.is_some() {
            stop_audition(app, &mut editor);
        } else if let (Some(tail), Some(head)) = editor.clips() {
            let samples = mix::preview(tail, head, plan);
            let resume = app.playing().then_some(app.generation);
            if resume.is_some() { app.toggle(); }
            app.audio.send(AudioCmd::PreviewMix(samples));
            editor.audition = Some((Instant::now(), resume));
        }
    } else if !playing && editor.audition.is_some_and(|(at, _)| at.elapsed() >= Duration::from_millis(400)) {
        stop_audition(app, &mut editor);
    }
    if commands.retry { editor.clips.retain(|_, clip| clip.is_some()); }
    editor.request(app);
    if editor.audition.is_some() { ctx.request_repaint_after(Duration::from_millis(120)); }
    app.mix_editor = Some(editor);
}

fn stop_audition(app: &mut App, editor: &mut Editor) {
    if let Some((_, resume)) = editor.audition.take() {
        app.audio.send(AudioCmd::StopMixPreview);
        if resume == Some(app.generation) && !app.playing() {
            app.toggle();
        }
    }
}

fn modes(ui: &mut Ui, selected: Option<Mode>) -> Option<Mode> {
    let choices = Mode::ALL.map(|mode| {
        let (title, sub) = match mode {
            Mode::Even => (tr!("mix-mode-even"), tr!("mix-mode-even-time")),
            Mode::Silk => (tr!("mix-mode-silk"), tr!("mix-mode-silk-time")),
            Mode::Quick => (tr!("mix-mode-quick"), tr!("mix-mode-quick-time")),
            Mode::Late => (tr!("mix-mode-late"), tr!("mix-mode-late-time")),
            Mode::Bass => (tr!("mix-mode-bass"), tr!("mix-mode-bass-time")),
            Mode::Sweep => (tr!("mix-mode-sweep"), tr!("mix-mode-sweep-time")),
        };
        (mode, title, sub)
    });
    let cols = if ui.available_width() > 340.0 { 3 } else { 2 };
    let mut picked = None;
    for row in choices.chunks(cols) {
        ui.columns(cols, |columns| {
            for (column, (mode, title, sub)) in columns.iter_mut().zip(row) {
                let active = selected == Some(*mode);
                let (rect, response) = column.allocate_exact_size(vec2(column.available_width(), 46.0), Sense::click());
                let response = widgets::named(response, title);
                let fill = if active { OVERLAP.gamma_multiply(0.23) } else { theme::glass(if response.hovered() { 0.13 } else { 0.075 }) };
                column.painter().rect_filled(rect, 9.0, fill);
                if active {
                    column.painter().rect_stroke(rect, 9.0, Stroke::new(1.1, OVERLAP.gamma_multiply(0.80)), egui::StrokeKind::Inside);
                }
                widgets::text_at(column, rect.min + vec2(9.0, 7.0), title, theme::semibold(13.0), theme::text(), rect.width() - 18.0);
                widgets::text_at(column, rect.min + vec2(9.0, 25.0), sub, theme::regular(11.0), theme::text_dim(), rect.width() - 18.0);
                if response.clicked() { picked = Some(*mode); }
            }
        });
    }
    picked
}

fn advanced(ui: &mut Ui, plan: &mut Transition, from_ms: u32, to_ms: u32) -> bool {
    ui.spacing_mut().slider_width = (ui.available_width() - 94.0).clamp(60.0, 255.0);
    let mut changed = seconds(ui, &mut plan.length_ms, 500, 15_000.min(from_ms).min(to_ms).max(500), tr!("mix-editor-duration"));
    let out_max = CLIP_MS.min(from_ms).max(plan.length_ms);
    changed |= seconds(ui, &mut plan.before_end_ms, plan.length_ms, out_max, tr!("mix-editor-exit"));
    let in_max = CLIP_MS.min(to_ms).saturating_sub(plan.length_ms);
    changed |= seconds(ui, &mut plan.cue_in_ms, 0, in_max, tr!("mix-editor-entry"));
    ui.columns(2, |cols| {
        changed |= options(&mut cols[0], "outgoing-fade", tr!("mix-editor-out-volume"), &mut plan.outgoing, &curves());
        changed |= options(&mut cols[1], "incoming-fade", tr!("mix-editor-in-volume"), &mut plan.incoming, &curves());
    });
    ui.columns(2, |cols| {
        changed |= options(&mut cols[0], "mix-eq", tr!("mix-editor-eq"), &mut plan.eq, &[
            (Eq::Flat, tr!("mix-editor-flat")), (Eq::Bass, tr!("mix-editor-bass")),
            (Eq::Middle, tr!("mix-editor-mid")), (Eq::Treble, tr!("mix-editor-treble")),
        ]);
        changed |= options(&mut cols[1], "mix-filter", tr!("mix-editor-effect"), &mut plan.effect, &[
            (Effect::Flat, tr!("mix-editor-flat")), (Effect::LowPass, tr!("mix-editor-low-pass")), (Effect::HighPass, tr!("mix-editor-high-pass")),
        ]);
    });
    changed
}

fn selector(ui: &mut Ui, editor: &Editor, selected: &mut usize) {
    egui::ComboBox::from_id_salt("mix-pair").width(ui.available_width()).truncate()
        .selected_text(tr!("mix-editor-pair", index = *selected + 1, total = editor.pairs()))
        .height(260.0)
        .show_ui(ui, |ui| {
            egui::ScrollArea::vertical().max_height(240.0).show_rows(ui, 24.0, editor.pairs(), |ui, rows| {
                for index in rows {
                    let title = format!("{} → {}", editor.tracks[index].title, editor.tracks[index + 1].title);
                    if ui.add(egui::Button::selectable(*selected == index, title).truncate()).clicked() {
                        *selected = index;
                    }
                }
            });
        });
}

fn clip_duration(clip: Option<&Clip>, track: &Track) -> u32 {
    clip.map_or_else(|| track.duration.unwrap_or(180).saturating_mul(1000), |c| c.duration_ms).max(1)
}

const SIDE_MS: f32 = 3800.0;

fn timeline(ui: &mut Ui, from: &Track, to: &Track, tail: Option<&Clip>, head: Option<&Clip>, duration: [u32; 2], plan: &mut Transition) -> bool {
    egui::Frame::new().fill(theme::glass(0.07)).corner_radius(13).inner_margin(10).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 5.0;
        let mut changed = lane(ui, from, true, tail, duration[0], plan);
        changed |= lane(ui, to, false, head, duration[1], plan);
        let seconds = format!("{:.1}", plan.length_ms as f32 / 1000.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(tr!("mix-editor-overlap", seconds = seconds.as_str())).size(12.0).color(OVERLAP));
        });
        changed
    }).inner
}

fn lane(ui: &mut Ui, track: &Track, outgoing: bool, clip: Option<&Clip>, duration_ms: u32, plan: &mut Transition) -> bool {
    let color = if outgoing { OUTGOING } else { INCOMING };
    let direction = if outgoing { tr!("mix-editor-outgoing") } else { tr!("mix-editor-incoming") };
    let span = duration_ms.min(CLIP_MS);
    let cue = if outgoing { duration_ms.saturating_sub(plan.before_end_ms) } else { plan.cue_in_ms };
    ui.horizontal(|ui| {
        let (art, _) = ui.allocate_exact_size(vec2(31.0, 31.0), Sense::hover());
        widgets::paint_cover(ui, art, &track.thumbs, 6.0, 1.0);
        ui.vertical(|ui| {
            let mut line = direction.to_string();
            if let Some(clip) = clip {
                if let Some(bpm) = clip.bpm {
                    line += &format!("  ·  {}", tr!("mix-editor-bpm", bpm = u32::from(bpm)));
                }
                if let Some(key) = clip.key {
                    line += &format!("  ·  {key}");
                }
            }
            ui.add(egui::Label::new(RichText::new(line).size(10.0).color(color).strong()).truncate());
            ui.add(egui::Label::new(RichText::new(&track.title).size(14.0).strong()).truncate());
        });
    });

    let (wave, response) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::hover());
    let total_ms = plan.length_ms as f32 + 2.0 * SIDE_MS;
    let relative = |fraction| fraction * total_ms - SIDE_MS;
    let x = |ms: f32| egui::lerp(wave.x_range(), (ms + SIDE_MS) / total_ms);
    let (start, end) = (x(0.0), x(plan.length_ms as f32));
    let painter = ui.painter_at(wave);
    painter.rect_filled(wave, 7.0, theme::shade(0.24));
    let overlap = Rect::from_x_y_ranges(start..=end, wave.y_range());
    painter.rect_filled(overlap, 4.0, OVERLAP.gamma_multiply(0.18));
    painter.vline(end, wave.y_range(), Stroke::new(1.0, OVERLAP.gamma_multiply(0.70)));
    painter.hline(wave.x_range(), wave.center().y, Stroke::new(1.0, theme::glass(0.12)));
    if let Some(clip) = clip.filter(|clip| !clip.peaks.is_empty()) {
        let clip_ms = (clip.duration_ms - clip.offset_ms).min(CLIP_MS).max(1) as f32;
        for i in 0..116 {
            let fraction = (i as f32 + 0.5) / 116.0;
            let track_ms = cue as f32 + relative(fraction);
            let clip_t = (track_ms - clip.offset_ms as f32) / clip_ms;
            if !(0.0..1.0).contains(&clip_t) { continue; }
            let sample = clip.peaks[(clip_t * clip.peaks.len() as f32) as usize];
            let height = 1.0 + sample.sqrt() * 18.0;
            let xx = egui::lerp(wave.x_range(), fraction);
            let amount = if (start..=end).contains(&xx) { 1.0 } else if (xx < start) == outgoing { 0.62 } else { 0.23 };
            painter.vline(xx, (wave.center().y - height)..=(wave.center().y + height), Stroke::new(1.35, color.gamma_multiply(amount)));
        }
    }
    let shape = plan.shape(!outgoing);
    let envelope: Vec<Pos2> = (0..=28).map(|i| {
        let t = i as f32 / 28.0;
        let g = shape.gain(if outgoing { 1.0 - t } else { t });
        pos2(egui::lerp(start..=end, t), egui::lerp((wave.bottom() - 4.0)..=(wave.top() + 4.0), g))
    }).collect();
    painter.add(egui::Shape::line(envelope, Stroke::new(1.7, color)));
    painter.vline(start, wave.y_range(), Stroke::new(1.2, color));

    let control = Rect::from_center_size(pos2(start, wave.center().y), vec2(38.0, wave.height()));
    let handle = ui.interact(control, response.id.with("cue"), Sense::drag());
    let handle = widgets::named(handle, if outgoing { tr!("mix-editor-exit") } else { tr!("mix-editor-entry") });
    let grip = Rect::from_center_size(pos2(start, wave.center().y), vec2(12.0, 24.0));
    painter.rect_filled(grip, 4.0, if handle.dragged() { Color32::WHITE } else { color });
    for dx in [-2.0, 2.0] {
        painter.vline(start + dx, (grip.top()+6.0)..=(grip.bottom()-6.0), Stroke::new(1.0, Color32::from_gray(55)));
    }
    if handle.drag_started() {
        ui.data_mut(|data| data.insert_temp(handle.id, cue));
    }
    if handle.dragged()
        && let Some(delta) = handle.total_drag_delta()
        && let Some(origin) = ui.data(|data| data.get_temp::<u32>(handle.id))
    {
        let ms = origin as f32 - delta.x * total_ms / wave.width().max(1.0);
        if outgoing {
            let before = (duration_ms as f32 - ms).round() as u32;
            plan.before_end_ms = before.clamp(plan.length_ms.min(span), span);
        } else {
            plan.cue_in_ms = (ms.round().max(0.0) as u32).min(span.saturating_sub(plan.length_ms));
        }
        return true;
    }
    false
}

fn seconds(ui: &mut Ui, value: &mut u32, min: u32, max: u32, title: impl Into<egui::WidgetText>) -> bool {
    let mut amount = *value as f32 / 1000.0;
    ui.label(title);
    let changed = ui.add(egui::Slider::new(&mut amount, min as f32 / 1000.0..=max as f32 / 1000.0)
        .step_by(0.1).fixed_decimals(1).suffix(" s")).changed();
    if changed { *value = (amount * 1000.0).round() as u32; }
    changed
}

fn curves() -> [(Curve, String); 3] {
    [(Curve::Linear, tr!("mix-editor-linear").to_string()), (Curve::Smooth, tr!("mix-editor-smooth").to_string()), (Curve::Late, tr!("mix-editor-late").to_string())]
}

fn options<T: Copy + PartialEq, L: Into<egui::WidgetText> + Clone>(ui: &mut Ui, id: &str, label: impl Into<egui::WidgetText>, value: &mut T, choices: &[(T, L)]) -> bool {
    let before = *value;
    let text = choices.iter().find(|(option, _)| *option == *value).map(|(_, name)| name.clone().into()).unwrap_or_default();
    ui.add(egui::Label::new(label).truncate());
    egui::ComboBox::from_id_salt(id).width(ui.available_width()).truncate().selected_text(text).show_ui(ui, |ui| {
        for (option, label) in choices { ui.selectable_value(value, *option, label.clone()); }
    });
    before != *value
}
