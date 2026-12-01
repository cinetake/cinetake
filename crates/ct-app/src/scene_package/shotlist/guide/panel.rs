//! Read-only guide content. The surrounding controller owns import confirmation,
//! current-document authority and applying returned selection actions.

use super::{Guide, display_text};
use crate::ui::widgets::ComboBoxExt as _;
use ct_i18n::tr;
use egui::{Button, Label, ScrollArea, Ui};

#[derive(Debug, Default, PartialEq, Eq)]
pub(in crate::scene_package::shotlist) struct PanelActions {
    pub select: Option<String>,
    pub needs_cjk: bool,
}

pub(in crate::scene_package::shotlist) fn show(ui: &mut Ui, guide: &Guide) -> PanelActions {
    let mut actions = PanelActions::default();
    if guide.is_empty() {
        ui.label(tr("shotlist-guide-empty"));
        return actions;
    }
    let index = guide.selected_index().unwrap_or(0);
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(index > 0, Button::new(tr("shotlist-guide-previous")))
            .clicked()
        {
            actions.select = guide.shot_at(index - 1).map(|shot| shot.id.clone());
        }
        ui.label(ct_i18n::tr!(
            "shotlist-guide-position",
            position = (index + 1) as i64,
            total = guide.len() as i64
        ));
        if ui
            .add_enabled(
                index + 1 < guide.len(),
                Button::new(tr("shotlist-guide-next")),
            )
            .clicked()
        {
            actions.select = guide.shot_at(index + 1).map(|shot| shot.id.clone());
        }
    });
    let selected = guide
        .selected_shot()
        .map(|s| display_text(&s.title, false))
        .unwrap_or_default();
    egui::ComboBox::from_id_salt(("shotlist_guide_shot", &guide.manifest().project_ref))
        .selected_text(selected)
        .width(ui.available_width())
        .height(220.0)
        .show_choices(ui, |ui| {
            let row_height = ui.spacing().interact_size.y;
            ScrollArea::vertical()
                .id_salt("shotlist_guide_choices")
                .max_height(220.0)
                .show_rows(ui, row_height, guide.len(), |ui, range| {
                    for at in range {
                        let shot = guide.shot_at(at).expect("bounded guide index");
                        actions.needs_cjk |=
                            crate::fonts::FontState::default().needs_cjk_for_text(&shot.title);
                        ui.push_id(&shot.id, |ui| {
                            // Only visible chooser rows are laid out. Their full
                            // title is separately shown below, without truncation.
                            let response = ui.add_sized(
                                [ui.available_width(), row_height],
                                Button::selectable(at == index, display_text(&shot.title, false))
                                    .truncate(),
                            );
                            if response.clicked() {
                                actions.select = Some(shot.id.clone());
                                ui.close();
                            }
                        });
                    }
                });
        });
    let Some(shot) = guide.selected_shot() else {
        return actions;
    };
    let canvas = &guide.manifest().canvas;
    ui.label(display_text(
        &format!(
            "{} · {} · {}",
            guide.manifest().package_id,
            guide.manifest().revision,
            shot.revision
        ),
        false,
    ));
    if let Some(language) = &guide.manifest().language {
        ui.label(display_text(language, false));
    }
    ui.label(ct_i18n::tr!(
        "shotlist-guide-canvas",
        width = i64::from(canvas.width),
        height = i64::from(canvas.height),
        num = i64::from(canvas.frame_rate.num),
        den = i64::from(canvas.frame_rate.den),
        rate = i64::from(canvas.sample_rate)
    ));
    if guide.manifest().ignored_media > 0 {
        ui.label(tr("shotlist-guide-media-ignored"));
    }
    ScrollArea::vertical()
        .id_salt((
            "shotlist_guide_text",
            &guide.manifest().project_ref,
            &guide.manifest().revision,
            &shot.id,
        ))
        .max_height(ui.available_height().max(120.0))
        .show(ui, |ui| {
            if let Some(scene) = guide.scene_for(shot) {
                ui.strong(tr("shotlist-guide-scene"));
                literal(ui, scene.title.as_deref().unwrap_or(&scene.id), false);
            }
            ui.strong(tr("shotlist-guide-shot-title"));
            literal(ui, &shot.title, false);
            ui.strong(tr("shotlist-guide-instruction"));
            literal(ui, &shot.instruction, true);
            if let Some(narration) = &shot.narration_text {
                ui.strong(tr("shotlist-guide-narration"));
                literal(ui, narration, true);
            }
            if let Some(target) = shot.target_duration {
                ui.label(ct_i18n::tr!(
                    "shotlist-guide-target",
                    seconds = format!("{:.3}", target.as_seconds()),
                    ticks = target.ticks().to_string()
                ));
            }
            if shot.reference_media_id.is_some() {
                ui.label(tr("shotlist-guide-reference-ignored"));
            }
        });
    actions
}

fn literal(ui: &mut Ui, raw: &str, multiline: bool) {
    // Label does not interpret markup or construct an executable hyperlink.
    // Every foreign field owns its own isolate, including its accessible text.
    ui.add(
        Label::new(display_text(raw, multiline))
            .wrap()
            .selectable(true),
    );
}
