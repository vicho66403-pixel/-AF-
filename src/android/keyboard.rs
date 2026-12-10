//! The Java text editor owns the system keyboard. Decide after egui has processed the tap
//! and laid out the focused field, including frames where the navigation bar disappears.
use egui::{Context, Event, Id};

fn reopen_id() -> Id { Id::unique("android-reopen-keyboard") }

pub(crate) fn reopen(ctx: &Context) {
    ctx.data_mut(|d| d.insert_temp(reopen_id(), true));
}

pub(crate) fn blur(ctx: &Context) {
    ctx.data_mut(|d| d.remove_temp::<bool>(reopen_id()));
    ctx.memory_mut(|m| {
        if let Some(editor) = m.focused() {
            m.surrender_focus(editor);
        }
    });
}

pub(super) fn update(ctx: &Context) -> Option<bool> {
    // The native surface has no Android text editor. Sending it winit's IME request as
    // well can hide or retarget the keyboard just shown for MainActivity.KeyboardView.
    let ime = ctx.output_mut(|out| out.ime.take());
    if ctx.will_discard() {
        return None;
    }
    let focused = ctx.text_edit_focused();
    let tapped = ime.is_some_and(|ime| ctx.input(|i| i.events.iter().any(|e| matches!(e,
        Event::PointerButton { pos, pressed: false, .. } if ime.rect.contains(*pos)))));
    ctx.data_mut(|d| {
        let force = d.remove_temp::<bool>(reopen_id()).unwrap_or_default();
        let shown = d.get_temp_mut_or_default::<bool>(Id::unique("android-keyboard-requested"));
        let changed = *shown != focused;
        *shown = focused;
        (changed || (focused && (force || tapped))).then_some(focused)
    })
}
