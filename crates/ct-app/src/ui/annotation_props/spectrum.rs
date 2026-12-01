//! Spectrum style, its options and the discrete band choices share their guarded
//! commands with the palette.

use crate::EditorApp;
use crate::ui::annotations::commands::{Command, spectrum_style_label};
use crate::ui::widgets::ComboBoxExt as _;
use ct_i18n::tr;
use ct_model::annotation::{AnnotationKind, SpectrumBandCount, SpectrumInnerRadius, SpectrumStyle};
use ct_model::{Annotation, ClipId};
use egui::{ComboBox, Ui};

fn inner_radius_label(radius: SpectrumInnerRadius) -> String {
    if radius == SpectrumInnerRadius::Zero {
        tr("audio-spectrum-inner-radius-none")
    } else {
        ct_i18n::tr!(
            "audio-spectrum-inner-radius-value",
            percent = i64::from(radius.percent())
        )
    }
}

pub(super) fn show(ui: &mut Ui, app: &mut EditorApp, id: ClipId, annotation: &Annotation) {
    if annotation.kind != AnnotationKind::AudioSpectrum {
        return;
    }
    let enabled = ui.is_enabled();
    let selected_here = app.state.selection.as_slice() == [id];
    style(ui, app, id, annotation, enabled && selected_here);

    let label = tr("audio-spectrum-bands");
    ui.label(&label);
    let mut selected = annotation.spectrum_bands;
    let response = ComboBox::from_id_salt(("spectrum_band_count", id))
        .selected_text(selected.count().to_string())
        .width(ui.available_width())
        .show_choices(ui, |ui| {
            for bands in SpectrumBandCount::ALL {
                ui.selectable_value(&mut selected, bands, bands.count().to_string());
            }
        });
    crate::ui::widgets::accessible_name(&response.response, &label);
    response
        .response
        .on_hover_text(tr("audio-spectrum-bands-hint"));
    if enabled && selected != annotation.spectrum_bands && selected_here {
        Command::SetSpectrumBands(selected).execute(app);
    }
}

/// Style choice plus the options of the current style (inner radius or fill).
fn style(ui: &mut Ui, app: &mut EditorApp, id: ClipId, annotation: &Annotation, active: bool) {
    let current = annotation.spectrum_style;
    let label = tr("audio-spectrum-style");
    ui.label(&label);
    let mut chosen = current;
    let response = ComboBox::from_id_salt(("spectrum_style", app.doc.instance_id(), id))
        .selected_text(tr(spectrum_style_label(current)))
        .width(ui.available_width())
        .show_choices(ui, |ui| {
            for choice in SpectrumStyle::CHOICES {
                // Keep the current options when the current style is chosen again.
                let value = if choice.same_style(current) {
                    current
                } else {
                    choice
                };
                ui.selectable_value(&mut chosen, value, tr(spectrum_style_label(choice)));
            }
        });
    crate::ui::widgets::accessible_name(&response.response, &label);
    response
        .response
        .on_hover_text(tr("audio-spectrum-style-hint"));
    if active && !chosen.same_style(current) {
        Command::SetSpectrumStyle(chosen).execute(app);
        return;
    }
    match current {
        SpectrumStyle::Bars => {}
        SpectrumStyle::Radial { inner_radius } => {
            let label = tr("audio-spectrum-inner-radius");
            ui.label(&label);
            let mut radius = inner_radius;
            let response =
                ComboBox::from_id_salt(("spectrum_inner_radius", app.doc.instance_id(), id))
                    .selected_text(inner_radius_label(radius))
                    .width(ui.available_width())
                    .show_choices(ui, |ui| {
                        for choice in SpectrumInnerRadius::ALL {
                            ui.selectable_value(&mut radius, choice, inner_radius_label(choice));
                        }
                    });
            crate::ui::widgets::accessible_name(&response.response, &label);
            if active && radius != inner_radius {
                Command::SetSpectrumInnerRadius(radius).execute(app);
            }
        }
        SpectrumStyle::Line { fill } => {
            let mut checked = fill;
            if ui
                .checkbox(&mut checked, tr("audio-spectrum-line-fill"))
                .changed()
                && active
                && checked != fill
            {
                Command::ToggleSpectrumLineFill.execute(app);
            }
        }
    }
}
