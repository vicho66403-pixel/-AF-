//! Observe horizontal touches on a song without claiming the vertical list's drag.
use egui::{Event, Id, Pos2, Rect, Response, TouchDeviceId, TouchId, TouchPhase, Ui};

const DISTANCE: f32 = 60.0;
const SLOP: f32 = 10.0;

#[derive(Clone, Copy)]
struct Finger {
    device: TouchDeviceId,
    id: TouchId,
    start: Pos2,
    at: f64,
    progress: f32,
    direction: Option<Direction>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Direction {
    Right,
    Left,
}

#[derive(Default, PartialEq, Debug)]
pub(super) enum Swipe {
    #[default]
    Idle,
    Dragging(Direction, f32),
    Released(Direction),
}

fn track(finger: &mut Option<Finger>, events: &[Event], hit: Rect, now: f64, hold: f64) -> Swipe {
    let mut result = Swipe::Idle;
    for event in events {
        let Event::Touch { device_id, id, phase, pos, .. } = *event else { continue };
        match phase {
            TouchPhase::Start => {
                *finger = hit.contains(pos).then_some(Finger { device: device_id, id, start: pos, at: now, progress: 0.0, direction: None });
            }
            TouchPhase::Cancel => *finger = None,
            TouchPhase::Move | TouchPhase::End => {
                let Some(active) = finger.as_mut() else { continue };
                let delta = pos - active.start;
                if (device_id, id) != (active.device, active.id) || now - active.at > 1.5
                    || (active.direction.is_none() && now - active.at >= hold)
                    || delta.y.abs() > SLOP.max(delta.x.abs() * 0.45)
                {
                    *finger = None;
                    continue;
                }
                let distance = delta.x.abs();
                let direction = if delta.x > 0.0 { Direction::Right } else { Direction::Left };
                if distance > SLOP && *active.direction.get_or_insert(direction) != direction {
                    *finger = None;
                    continue;
                }
                active.progress = if distance > SLOP { (distance / DISTANCE).min(1.0) } else { 0.0 };
                if phase == TouchPhase::End {
                    if distance >= DISTANCE { result = Swipe::Released(direction); }
                    *finger = None;
                }
            }
        }
    }
    finger.and_then(dragging).unwrap_or(result)
}

fn dragging(finger: Finger) -> Option<Swipe> {
    finger.direction.filter(|_| finger.progress > 0.0).map(|d| Swipe::Dragging(d, finger.progress))
}

// The shelf handles dragging before it lays out its children. Hit-test the same clipped
// song regions that were on screen at touchdown, and retain that decision through release.
const SHELF_TAG: &str = "song-swipe-shelf";

#[derive(Clone, Default)]
struct ShelfTouches {
    song_rects: Vec<Rect>,
    started_on_song: bool,
}

pub(super) fn shelf_contents<R>(ui: &mut Ui, id: Id, add: impl FnOnce(&mut Ui) -> R) -> R {
    let info = egui::UiStackInfo::default().with_tag_value(SHELF_TAG, id);
    ui.scope_builder(egui::UiBuilder::new().ui_stack_info(info), add).inner
}

pub(super) fn begin_shelf(ui: &Ui, id: Id) -> (bool, bool) {
    let start = ui.input(|i| i.events.iter().find_map(|e| match e {
        Event::Touch { phase: TouchPhase::Start, pos, .. } => Some(*pos),
        _ => None,
    }));
    let in_layer = start.is_some_and(|pos| ui.ctx().layer_id_at(pos) == Some(ui.layer_id()));
    ui.data_mut(|d| {
        let shelf = d.get_temp_mut_or_default::<ShelfTouches>(id);
        if let Some(pos) = start {
            shelf.started_on_song = in_layer && shelf.song_rects.iter().any(|rect| rect.contains(pos));
        }
        shelf.song_rects.clear();
        (shelf.started_on_song, start.is_some() && shelf.started_on_song)
    })
}

pub(super) fn read(ui: &Ui, row: &Response, song: &str, hit: Rect) -> Swipe {
    let hit = hit.intersect(row.interact_rect).intersect(ui.clip_rect());
    if row.enabled() && hit.is_positive()
        && let Some(shelf) = ui.stack().iter().find_map(|node| node.tags().get_downcast::<Id>(SHELF_TAG))
    {
        ui.data_mut(|d| d.get_temp_mut_or_default::<ShelfTouches>(*shelf).song_rects.push(hit));
    }
    let key = row.id.with(("song-swipe", song));
    let mut finger = ui.data(|d| d.get_temp::<Finger>(key));
    let (touch, start, multiple, different) = ui.input(|i| {
        let mut touches = i.events.iter().filter_map(|e| match e {
            Event::Touch { device_id, id, .. } => Some((*device_id, *id)),
            _ => None,
        });
        let first = touches.next();
        let start = i.events.iter().find_map(|e| match e {
            Event::Touch { phase: TouchPhase::Start, pos, .. } => Some(*pos),
            _ => None,
        });
        (first.is_some(), start, i.multi_touch().is_some(), first.is_some_and(|id| touches.any(|other| other != id)))
    });
    let last = finger.is_some();
    let swipe = if !row.enabled() || multiple || different || start.is_some_and(|pos| ui.ctx().layer_id_at(pos) != Some(row.layer_id)) {
        finger = None;
        Swipe::Idle
    } else if !touch {
        // A virtualized row may have missed the release while it was offscreen.
        if last && !ui.input(|i| i.any_touches()) {
            finger = None;
        }
        finger.and_then(dragging).unwrap_or_default()
    } else {
        let hold = ui.ctx().options(|o| o.input_options.max_click_duration);
        ui.input(|i| track(&mut finger, &i.events, hit, i.time, hold))
    };
    if let Some(f) = finger { ui.data_mut(|d| d.insert_temp(key, f)); }
    else if last { ui.data_mut(|d| d.remove::<Finger>(key)); }
    swipe
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, RawInput, Sense, pos2, vec2};

    fn touch(id: u64, phase: TouchPhase, x: f32, y: f32) -> Event {
        Event::Touch { device_id: TouchDeviceId(1), id: TouchId(id), phase, pos: pos2(x, y), force: None }
    }

    #[test]
    fn each_horizontal_swipe_targets_its_original_song_once() {
        let ctx = Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(320.0, 240.0));
        let mut songs = Vec::new();
        let mut frame = |time, events| {
            let raw = RawInput { time: Some(time), screen_rect: Some(screen), events, ..Default::default() };
            let mut output = ctx.run_ui(raw, |ui| {
                for (n, song) in ["first", "second"].iter().enumerate() {
                    let rect = Rect::from_min_size(pos2(8.0, 10.0 + n as f32 * 60.0), vec2(272.0, 58.0));
                    let row = ui.interact(rect, ui.scope_id().with(n), Sense::click());
                    if let Swipe::Released(direction) = read(ui, &row, song, rect) { songs.push((*song, direction)); }
                }
            });
            output.textures_delta.clear();
        };
        frame(0.0, vec![]);
        frame(0.1, vec![touch(0, TouchPhase::Start, 24.0, 90.0)]);
        frame(0.2, vec![touch(0, TouchPhase::Move, 103.0, 91.0)]);
        frame(0.3, vec![touch(0, TouchPhase::End, 120.0, 92.0)]);
        frame(0.4, vec![]);
        frame(0.45, vec![touch(0, TouchPhase::Start, 175.0, 35.0)]);
        frame(0.5, vec![touch(0, TouchPhase::Move, 98.0, 36.0)]);
        frame(0.55, vec![touch(0, TouchPhase::End, 80.0, 36.0)]);
        frame(0.6, vec![]);
        assert_eq!(songs, [("second", Direction::Right), ("first", Direction::Left)]);
    }

    #[test]
    fn vertical_scroll_tap_short_drag_long_press_and_cancellation_do_not_swipe() {
        let hit = Rect::from_min_size(Pos2::ZERO, vec2(260.0, 60.0));
        for (x, y, delay, end) in [
            (44.0, 23.0, 0.1, TouchPhase::End), (11.0, 20.0, 0.1, TouchPhase::End),
            (132.0, 110.0, 0.1, TouchPhase::End), (136.0, 20.0, 1.0, TouchPhase::End),
            (136.0, 20.0, 0.1, TouchPhase::Cancel),
        ] {
            let mut finger = None;
            track(&mut finger, &[touch(0, TouchPhase::Start, 40.0, 20.0)], hit, 0.0, 0.8);
            assert_eq!(track(&mut finger, &[touch(0, end, x, y)], hit, delay, 0.8), Swipe::Idle);
        }
        let mut finger = None;
        track(&mut finger, &[touch(0, TouchPhase::Start, 30.0, 20.0), touch(0, TouchPhase::Move, 34.0, 48.0)], hit, 0.0, 0.8);
        assert_eq!(track(&mut finger, &[touch(0, TouchPhase::End, 115.0, 20.0)], hit, 0.3, 0.8), Swipe::Idle);
    }
}
