use super::{Actions, ExportForm, Provenance, text};
use ct_i18n::tr;
use egui::{TextEdit, Ui};

pub(super) const MAX_LICENSE_BYTES: usize = 1024 * 1024;

/// Changes are detected by widget responses, not by cloning a potentially large
/// license every frame. Root applies byte limits and outgoing schema validation.
pub(super) fn show(
    ui: &mut Ui,
    form: &mut ExportForm,
    actions: &mut Actions,
    allow_declaration: bool,
) -> bool {
    let mut changed = false;
    changed |= input(ui, actions, "scene-package-language", &mut form.language);
    ui.collapsing(tr("scene-package-rights"), |ui| {
        ui.label(tr("take-session-rights-note"));
        changed |= ui
            .checkbox(
                &mut form.redistributable,
                tr("take-session-redistributable"),
            )
            .changed();
        changed |= input(ui, actions, "scene-package-license", &mut form.license);
        changed |= input(ui, actions, "scene-package-source", &mut form.rights_source);
        changed |= input(
            ui,
            actions,
            "scene-package-attribution",
            &mut form.attribution,
        );
        changed |= ui
            .checkbox(&mut form.attach_license, tr("scene-package-license-attach"))
            .changed();
        if form.attach_license {
            ui.label(tr("scene-package-license-text"));
            text::seen(actions, &form.license_text);
            let response = ui.add(
                TextEdit::multiline(&mut form.license_text)
                    .char_limit(MAX_LICENSE_BYTES)
                    .desired_rows(6)
                    .desired_width(f32::INFINITY),
            );
            crate::ui::widgets::accessible_name(&response, &tr("scene-package-license-text"));
            changed |= response.changed();
            if !license_valid(form) {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    tr("take-session-license-limit"),
                );
            }
        }
    });
    if !allow_declaration {
        return changed;
    }
    ui.collapsing(tr("take-session-provenance"), |ui| {
        ui.label(tr("take-session-provenance-note"));
        changed |= ui
            .radio_value(
                &mut form.provenance,
                Provenance::Unknown,
                tr("scene-package-unknown"),
            )
            .changed();
        changed |= ui
            .radio_value(
                &mut form.provenance,
                Provenance::DeclaredNonSynthetic,
                tr("take-session-nonsynthetic"),
            )
            .changed();
        changed |= ui
            .radio_value(
                &mut form.provenance,
                Provenance::Synthetic,
                tr("take-session-synthetic"),
            )
            .changed();
        if form.provenance != Provenance::Unknown {
            changed |= input(ui, actions, "scene-package-declarer", &mut form.declarer);
        }
        if form.provenance == Provenance::Synthetic {
            changed |= input(
                ui,
                actions,
                "scene-package-reason",
                &mut form.synthetic_reason,
            );
        }
    });
    changed
}
pub(super) fn license_valid(form: &ExportForm) -> bool {
    !form.attach_license || form.license_text.len() <= MAX_LICENSE_BYTES
}
fn input(ui: &mut Ui, actions: &mut Actions, key: &str, value: &mut String) -> bool {
    ui.label(tr(key));
    text::seen(actions, value);
    let response = ui.add(
        TextEdit::singleline(value)
            .char_limit(4096)
            .desired_width(f32::INFINITY),
    );
    crate::ui::widgets::accessible_name(&response, &tr(key));
    response.changed()
}
