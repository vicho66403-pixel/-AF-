//! The top bar: back and the app's name, search and the app menu; or the search field.

use egui::{Align2, Rect, Sense, Ui, pos2, vec2};

use super::super::widgets::{self, menu_action, menu_popup};
use super::super::{Action, App, Page, shell};
use crate::theme::{self, icon};

/// From the screen's edge to a button's target, so its glyph lines up with the pages' margin.
const EDGE: f32 = 4.0;

/// The pages the bottom bar leads to, which have no back of their own.
fn root(page: &Page) -> bool {
    matches!(page, Page::Home | Page::Explore | Page::Library(_) | Page::SearchHub)
}

pub(super) fn bar(app: &mut App, ui: &mut Ui) {
    let full = ui.max_rect();
    let size = super::target();
    let cy = full.center().y;
    let slot = |x: f32| Rect::from_min_size(pos2(x, cy - size.y / 2.0), size);
    let searching = super::searching(app);
    let back = searching || (!root(&app.page) && !app.back.is_empty());
    let mut left = full.left() + EDGE;
    if back {
        if super::button(ui, slot(left), icon::CHEVRON_LEFT, 22.0, crate::tr!("nav-back"), theme::text()).clicked() {
            if app.mobile.search_over.as_ref() == Some(&app.page) {
                super::close_search(app);
            } else {
                app.nav_back(ui.ctx());
            }
        }
        left += size.x;
    }
    if searching {
        let field = Rect::from_min_max(pos2(left + if back { 4.0 } else { 12.0 }, cy - size.y / 2.0), pos2(full.right() - 12.0, cy + size.y / 2.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(field).layout(egui::Layout::left_to_right(egui::Align::Center)));
        shell::search_field(app, &mut child, field.size());
        return;
    }
    // Nothing draws the field now, so nothing would say it lost the focus.
    if app.page != Page::SearchHub {
        app.search_focused = false;
    }
    if app.page == Page::Slowdown {
        return;
    }
    if !back && app.page == Page::Home {
        if theme::af::ACTIVE {
            wordmark(ui, full, size.x, app.loading);
        } else {
            ui.painter().text(pos2(full.left() + 16.0, cy), Align2::LEFT_CENTER, "Music", theme::bold(22.0), theme::text());
        }
    }
    if app.page == Page::SearchHub {
        ui.painter().text(pos2(full.left() + 16.0, cy), Align2::LEFT_CENTER,
            crate::tr!("nav-search").to_uppercase(), theme::af::display(28.0), theme::af::ink());
    }
    let mut right = full.right() - EDGE - size.x;
    app_menu(app, ui, slot(right));
    right -= size.x;
    if theme::af::ACTIVE {
        let rect = slot(right);
        let label = crate::tr!("nav-made-for-you");
        let resp = widgets::named(ui.interact(rect, ui.scope_id().with("made-for-you"), Sense::click()), label);
        let active = app.page == Page::MadeForYou;
        let face = Rect::from_center_size(rect.center(), vec2(38.0, 31.0));
        let fill = if active { theme::af::SIGNAL } else { theme::glass(if resp.is_pointer_button_down_on() { 0.19 } else { 0.08 }) };
        ui.painter().rect_filled(face, 15.5, fill);
        let ink = if active { theme::af::COAL } else { theme::af::ink() };
        ui.painter().text(face.center(), Align2::CENTER_CENTER, "4U", theme::af::display(21.0), ink);
        if resp.clicked() {
            shell::blur_search(app, ui.ctx());
            app.actions.push(Action::Go(Page::MadeForYou));
        }
        if app.page == Page::Home {
            right -= size.x;
            let resp = super::button(ui, slot(right), icon::DISC_3, 22.0, crate::tr!("nav-slowdown"), theme::af::ink());
            if resp.clicked() {
                app.actions.push(Action::Go(Page::Slowdown));
            }
        }
    } else if super::button(ui, slot(right), icon::SEARCH, 21.0, crate::tr!("nav-search"), theme::text()).clicked() {
        super::open_search(app, ui.ctx());
    }
    if app.loading {
        let r = Rect::from_center_size(pos2(right - 16.0, cy), vec2(20.0, 20.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r));
        widgets::loader(&mut child);
    }
}

fn wordmark(ui: &Ui, full: Rect, target: f32, loading: bool) {
    let x = full.left() + 14.0;
    let badge = Rect::from_min_size(pos2(x, full.center().y - 17.0), vec2(34.0, 34.0));
    theme::af::logo().paint_at(ui, badge);
    let x = badge.right() + 9.0;
    let room = (full.right() - x - 3.0 * target - if loading { 30.0 } else { 7.0 }).max(1.0);
    let title = theme::af::NAME.to_ascii_uppercase();
    let full_name = ui.painter().layout_no_wrap(title.clone(), theme::af::display(30.0), theme::af::ink());
    let size = (30.0 * room / full_name.size().x).clamp(10.0, 30.0);
    let name = widgets::galley(ui, &title, theme::af::display(size), theme::af::ink(), room);
    ui.painter().galley(pos2(x, full.center().y - name.size().y * 0.5), name, theme::af::ink());
}

/// Open what the desktop's sidebar has and the bottom bar doesn't.
fn app_menu(app: &mut App, ui: &mut Ui, r: Rect) {
    let resp = super::button(ui, r, icon::SETTINGS, 23.0, crate::tr!("nav-app-menu"), theme::text());
    menu_popup(&resp).show(|ui| {
        widgets::menu_body(ui, 220.0);
        if menu_action(ui, Some(icon::USER), crate::tr!("settings-account")) {
            shell::open_account(app);
        }
        if menu_action(ui, Some(icon::SETTINGS), crate::tr!("settings-title")) {
            app.actions.push(Action::Go(Page::Settings));
        }
        if menu_action(ui, Some(icon::USERS), crate::tr!("nav-listen-together")) {
            app.actions.push(Action::Go(Page::Jam));
        }
        if menu_action(ui, Some(icon::LIBRARY), crate::tr!("transfer-title")) {
            app.actions.push(Action::Go(Page::Transfer));
        }
    });
}
