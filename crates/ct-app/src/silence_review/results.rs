//! Selected result rows and bounded navigation inside the existing drawer.
use super::*;
use ct_i18n::tr;
use egui::{Button, Ui};

const ROW_HEIGHT: f32 = 26.0;

pub(super) fn show(ui: &mut Ui, app: &mut EditorApp) {
    let count = app.silence_review.ranges.len();
    if count == 0 {
        ui.label(tr("silence-empty"));
        app.silence_review.scroll_to_results = false;
        app.silence_review.reveal_result = None;
        return;
    }
    let selected = navigation::selected_result(app);
    if let Some(index) = selected {
        ui.label(ct_i18n::tr!(
            "silence-position",
            current = (index + 1) as i64,
            total = count as i64
        ));
    } else {
        ui.label(ct_i18n::tr!("silence-count", total = count as i64));
    }
    ui.horizontal_wrapped(|ui| {
        for command in [commands::Command::Previous, commands::Command::Next] {
            if ui
                .add_enabled(command.enabled(app), Button::new(command.label()))
                .clicked()
            {
                command.execute(app, ui.ctx());
            }
        }
    });
    // A command above may have just changed the exact selected range.
    let selected = navigation::selected_result(app);
    let reveal = app
        .silence_review
        .reveal_result
        .take()
        .filter(|index| Some(*index) == selected);
    let mut scroll = egui::ScrollArea::vertical()
        .id_salt("silence_results")
        .max_height(220.0);
    if let Some(index) = reveal {
        // show_rows includes item spacing in its pitch. Explicitly use the same
        // actual row height, so offscreen targets exist in this pass's viewport.
        scroll = scroll
            .vertical_scroll_offset(index as f32 * (ROW_HEIGHT + ui.spacing().item_spacing.y));
    }
    let mut clicked = None;
    // The inner list consumes ScrollIntoView before the outer drawer can see it.
    // Retain only this pass's actual row requests and also reveal the list in its
    // parent. Ordinary paint and unrelated accessibility actions do not scroll.
    let scroll_targets: Vec<_> = ui.input(|input| {
        input
            .events
            .iter()
            .filter_map(|event| {
                if let egui::Event::AccessKitActionRequest(request) = event
                    && request.target_tree == egui::accesskit::TreeId::ROOT
                    && request.action == egui::accesskit::Action::ScrollIntoView
                {
                    Some(request.target_node)
                } else {
                    None
                }
            })
            .collect()
    });
    let mut reveal_accessible_row = false;
    let results = scroll.show_rows(ui, ROW_HEIGHT, count, |ui, rows| {
        for index in rows {
            let range = &app.silence_review.ranges[index];
            let label = ct_i18n::tr!(
                "silence-select-range",
                start = range.start.clock(),
                end = range.end.clock()
            );
            // Keep virtual rows single-line even in narrow localized drawers;
            // the full label remains available through accessibility.
            let marked = batch::marked_ranges(app)
                .find(|(candidate, _)| *candidate == index)
                .map(|(_, range)| range.clone());
            ui.horizontal(|ui| {
                if let Some(range) = marked {
                    ui.add(egui::Label::new(tr("silence-batch-included")).truncate())
                        .on_hover_text(ct_i18n::tr!(
                            "silence-batch-included-range",
                            start = range.start.clock(),
                            end = range.end.clock()
                        ));
                }
                let response = ui.add_sized(
                    [ui.available_width(), ROW_HEIGHT],
                    Button::new(label)
                        .truncate()
                        .selected(selected == Some(index)),
                );
                reveal_accessible_row |= scroll_targets.contains(&response.id.accesskit_id());
                if response.clicked() {
                    clicked = Some(index);
                }
            });
        }
    });
    if std::mem::take(&mut app.silence_review.scroll_to_results)
        || reveal.is_some()
        || reveal_accessible_row
    {
        // Inner scrolling does not reveal a row clipped by the outer drawer.
        ui.scroll_to_rect(results.inner_rect, Some(egui::Align::BOTTOM));
    }
    if let Some(index) = clicked {
        select(app, index);
    }
}
