//! Borrowed, fixed-height rows. Only visible cue labels are formatted.

use crate::app::EditorApp;
use ct_model::ClipId;
use ct_model::captions::CaptionId;
use egui::{Button, ScrollArea, TextStyle, Ui};

#[derive(Debug)]
pub(super) struct Reveal {
    document: u64,
    epoch: u64,
    revision: u64,
    path: Vec<ClipId>,
    cue: CaptionId,
}

pub(super) fn request(app: &mut EditorApp, cue: CaptionId) {
    app.state.timeline.captions.reveal = Some(Reveal {
        document: app.doc.instance_id(),
        epoch: app.doc.editor.identity_epoch(),
        revision: app.doc.editor.revision(),
        path: app.doc.editor.path().to_vec(),
        cue,
    });
}

fn take_reveal(app: &mut EditorApp) -> Option<usize> {
    let reveal = app.state.timeline.captions.reveal.take()?;
    // Numeric cue IDs can be reused by imports, Undo, or deleting the highest ID
    // and adding a cue. A request must never follow that different cue.
    if reveal.document != app.doc.instance_id()
        || reveal.epoch != app.doc.editor.identity_epoch()
        || reveal.revision != app.doc.editor.revision()
        || reveal.path != app.doc.editor.path()
        || app.state.timeline.captions.selected != Some(reveal.cue)
    {
        return None;
    }
    app.project()
        .timeline
        .captions
        .cues
        .iter()
        .position(|cue| cue.id == reveal.cue)
}

pub(super) fn show(ui: &mut Ui, app: &mut EditorApp) {
    let reveal = take_reveal(app);
    let cues = &app.project().timeline.captions.cues;
    if cues.is_empty() {
        ui.label(ct_i18n::tr("cap-empty"));
    }
    let row_height = ui
        .spacing()
        .interact_size
        .y
        .max(ui.text_style_height(&TextStyle::Button) + 2.0 * ui.spacing().button_padding.y);
    let mut clicked: Option<(CaptionId, ct_model::Time)> = None;
    let mut needs_cjk = false;
    let mut scroll = ScrollArea::vertical()
        .id_salt(("caption_list", app.doc.instance_id(), app.doc.editor.path()))
        .max_height(150.0);
    if let Some(index) = reveal {
        scroll = scroll
            .vertical_scroll_offset(index as f32 * (row_height + ui.spacing().item_spacing.y));
    }
    scroll.show_rows(ui, row_height, cues.len(), |ui, rows| {
        for index in rows {
            let cue = &cues[index];
            let label = format!(
                "{} · {}",
                cue.start.timecode(app.frame_rate()),
                cue.text.lines().next().unwrap_or_default()
            );
            // An explicit UI ID also stabilizes child auto IDs when this cue
            // changes its sorted row. push_id alone still includes row position.
            let row = egui::Id::new((
                "caption_row",
                app.doc.instance_id(),
                app.doc.editor.path(),
                cue.id,
            ));
            ui.scope_builder(egui::UiBuilder::new().id(row), |ui| {
                let response = ui.add_sized(
                    [ui.available_width(), row_height],
                    Button::selectable(app.state.timeline.captions.selected == Some(cue.id), label)
                        .truncate(),
                );
                // show_rows includes an overscan row. Only presented labels
                // request optional system fonts; hidden cue text stays borrowed.
                if ui.is_rect_visible(response.rect) {
                    needs_cjk |= app
                        .fonts
                        .needs_cjk_for_text(cue.text.lines().next().unwrap_or_default());
                }
                if response.clicked() {
                    clicked = Some((cue.id, cue.start));
                }
            });
        }
    });
    if needs_cjk {
        app.fonts
            .ensure_cjk(ui.ctx(), app.settings.effective_language());
    }
    if let Some((id, start)) = clicked {
        app.finish_live_edit();
        super::select(app, Some(id));
        // This row is already visible. Selection must not reset a user's scroll
        // position on the next pass just because another visible row was clicked.
        app.state.timeline.captions.cancel_reveal();
        app.state.playhead = start;
    }
}

#[cfg(test)]
mod tests;
