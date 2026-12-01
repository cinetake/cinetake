//! Borrowed canonical metadata and stable, fixed-height visible marker rows.

use crate::{app::EditorApp, ui::widgets::accessible_name};
use ct_i18n::tr;
use ct_model::{ClipId, MarkerAddress};
use egui::{Button, Id, ScrollArea, TextStyle, Ui};

#[derive(Debug)]
pub(super) struct Reveal {
    document: u64,
    epoch: u64,
    revision: u64,
    path: Vec<ClipId>,
    address: MarkerAddress,
}

#[cfg(test)]
mod tests;

pub(super) fn request(app: &mut EditorApp, address: &MarkerAddress) {
    app.state.markers.reveal = Some(Reveal {
        document: app.doc.instance_id(),
        epoch: app.doc.editor.identity_epoch(),
        revision: app.doc.editor.revision(),
        path: app.doc.editor.path().to_vec(),
        address: address.clone(),
    });
}

pub(super) fn take_reveal(app: &mut EditorApp) -> Option<MarkerAddress> {
    let reveal = app.state.markers.reveal.take()?;
    // Deleting the largest local ID and adding a new point may reuse its address
    // without changing the identity epoch. Revision ownership matters as well.
    (reveal.document == app.doc.instance_id()
        && reveal.epoch == app.doc.editor.identity_epoch()
        && reveal.revision == app.doc.editor.revision()
        && reveal.path == app.doc.editor.path()
        && app.state.markers.selected.as_ref() == Some(&reveal.address))
    .then_some(reveal.address)
}

pub(super) fn row_height(ui: &Ui) -> f32 {
    ui.spacing()
        .interact_size
        .y
        .max(ui.text_style_height(&TextStyle::Button) + 2.0 * ui.spacing().button_padding.y)
}

pub(super) fn show(ui: &mut Ui, app: &mut EditorApp) {
    let reveal = take_reveal(app);
    let markers = app.project().timeline.resolved_marker_refs();
    let row_height = row_height(ui);
    let mut scroll = ScrollArea::vertical()
        .id_salt(("marker_rows", app.doc.instance_id(), app.doc.editor.path()))
        .max_height(180.0);
    if let Some(index) =
        reveal.and_then(|address| markers.iter().position(|marker| marker.address == address))
    {
        scroll = scroll
            .vertical_scroll_offset(index as f32 * (row_height + ui.spacing().item_spacing.y));
    }
    // A selected point outside its trim remains editable below. A missing list
    // row consumes only the one-shot scroll intent, never that selection.
    let mut clicked = None;
    let mut needs_cjk = false;
    if markers.is_empty() {
        ui.label(tr("marker-empty"));
    }
    scroll.show_rows(ui, row_height, markers.len(), |ui, rows| {
        for index in rows {
            let marker = &markers[index];
            let scope = tr(if marker.address.clip.is_some() {
                "marker-scope-clip"
            } else {
                "marker-scope-timeline"
            });
            let label = if marker.label.is_empty() {
                std::borrow::Cow::Owned(tr("marker-untitled"))
            } else {
                std::borrow::Cow::Borrowed(marker.label)
            };
            let prefix = format!("{} · {scope} · ", marker.time.timecode(app.frame_rate()));
            let text = format!("{prefix}{}", label.lines().next().unwrap_or_default());
            let full = format!("{prefix}{label}");
            let id = Id::new((
                "marker_row",
                app.doc.instance_id(),
                app.doc.editor.path(),
                &marker.address,
            ));
            ui.scope_builder(egui::UiBuilder::new().id(id), |ui| {
                let response = ui.add_sized(
                    [ui.available_width(), row_height],
                    Button::selectable(
                        app.state.markers.selected.as_ref() == Some(&marker.address),
                        text,
                    )
                    .truncate(),
                );
                accessible_name(&response, &full);
                // Virtualized overscan and the full accessible name are not
                // painted content. Only the visible row's first line qualifies.
                if ui.is_rect_visible(response.rect) {
                    needs_cjk |= app
                        .fonts
                        .needs_cjk_for_text(label.lines().next().unwrap_or_default());
                }
                if response.clicked() {
                    clicked = Some((marker.address.clone(), marker.time));
                }
                response.on_hover_ui(|ui| {
                    needs_cjk |= crate::ui::widgets::content_tooltip(ui, &app.fonts, &full);
                });
            });
        }
    });
    if needs_cjk {
        app.fonts
            .ensure_cjk(ui.ctx(), app.settings.effective_language());
    }
    if let Some((address, time)) = clicked {
        app.finish_live_edit();
        app.state.markers.selected = Some(address);
        app.state.markers.cancel_reveal();
        app.state.playhead = time;
    }
}
