//! Sibling hover switches only an already-open main menu, using egui popup memory.
use egui::{Button, Id, Popup, Response, Ui};

pub(super) fn show(ui: &mut Ui, keys: &[&str], mut contents: impl FnMut(usize, &mut Ui)) {
    let ids: Vec<Id> = keys
        .iter()
        .map(|key| ui.make_persistent_id(("main-menu-popup", key)))
        .collect();
    let before = open(ui, &ids);
    // Build every header before opening content: switching to an earlier sibling
    // must not leave the old popup in the pass or wait for traversal order.
    let buttons: Vec<Response> = keys
        .iter()
        .enumerate()
        .map(|(index, key)| {
            ui.push_id(key, |ui| {
                ui.add(Button::new(ct_i18n::tr(key)).selected(before == Some(index)))
            })
            .inner
        })
        .collect();
    // A combo box or context menu never activates main-menu hover navigation.
    // Clicks retain standard Popup::menu toggling, including clicking to close.
    if before.is_some()
        // A stationary pointer must not override keyboard/accessibility opening
        // on a later layout pass. Only an actual pointer move switches siblings.
        && ui.input(|input| input.pointer.delta() != egui::Vec2::ZERO)
        && !buttons.iter().any(Response::clicked)
        && let Some(index) = buttons.iter().position(Response::hovered)
        && before != Some(index)
    {
        Popup::open_id(ui.ctx(), ids[index]);
    }
    let align = crate::ui::direction::menu_align(ui.ctx());
    for (index, response) in buttons.iter().enumerate() {
        Popup::menu(response)
            .id(ids[index])
            .align(align)
            .show(|ui| crate::ui::direction::content(ui, |ui| contents(index, ui)));
    }
    if before != open(ui, &ids) {
        // Correct the active header's styling/accessibility in the final pass.
        // egui consumes input events before a discarded pass is rerun, so a click
        // is not toggled twice. There is no extra sticky menu-open state to clear.
        ui.ctx().request_discard("main menu selection changed");
    }
}

fn open(ui: &Ui, ids: &[Id]) -> Option<usize> {
    ids.iter().position(|&id| Popup::is_id_open(ui.ctx(), id))
}
