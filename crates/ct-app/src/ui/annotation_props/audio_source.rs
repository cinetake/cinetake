//! Audio sources use the containing timeline's track namespace.

use crate::app::EditorApp;
use crate::ui::widgets::ComboBoxExt as _;
use ct_i18n::tr;
use ct_model::annotation::{AnnotationKind, AudioVisualizerSource, SpectrumStyle};
use ct_model::{Annotation, ClipId};
use egui::{ComboBox, Ui};

pub(super) fn show(ui: &mut Ui, app: &mut EditorApp, id: ClipId, annotation: &Annotation) {
    let mut choices = vec![(
        AudioVisualizerSource::Composition,
        tr("audio-source-composition"),
    )];
    choices.extend(
        app.project()
            .timeline
            .tracks
            .iter()
            .enumerate()
            .map(|(index, track)| {
                (
                    AudioVisualizerSource::TrackPreMaster(track.id),
                    track.name.clone().unwrap_or_else(|| {
                        ct_i18n::tr!("timeline-track", index = (index + 1) as i64)
                    }),
                )
            }),
    );
    choices.push((AudioVisualizerSource::Unbound, tr("audio-source-unbound")));
    let mut source = annotation.audio_source;
    let current = choices.iter().find(|(value, _)| *value == source);
    let unavailable = source == AudioVisualizerSource::Unbound || current.is_none();
    let selected = current
        .map(|(_, name)| name.clone())
        .unwrap_or_else(|| tr("audio-source-unavailable"));
    let label = tr("audio-source-select");
    ui.label(&label);
    let response = ComboBox::from_id_salt(("annotation_audio_source", id))
        .selected_text(selected)
        .width(ui.available_width())
        .show_choices(ui, |ui| {
            for (value, name) in choices {
                let response = ui.selectable_value(&mut source, value, name);
                if matches!(value, AudioVisualizerSource::TrackPreMaster(_)) {
                    response.on_hover_text(tr("audio-source-track-hint"));
                }
            }
        });
    crate::ui::widgets::accessible_name(&response.response, &label);
    if matches!(source, AudioVisualizerSource::TrackPreMaster(_)) {
        response
            .response
            .on_hover_text(tr("audio-source-track-hint"));
    }
    if source != annotation.audio_source {
        super::change(app, id, false, |annotation| {
            annotation.audio_source = source
        });
    }
    if unavailable {
        ui.label(tr("audio-source-unavailable"));
    } else if source.is_composition() {
        ui.label(tr(match annotation.kind {
            AnnotationKind::AudioSpectrum
                if matches!(annotation.spectrum_style, SpectrumStyle::Radial { .. }) =>
            {
                "audio-spectrum-radial-source"
            }
            AnnotationKind::AudioSpectrum => "audio-spectrum-source",
            AnnotationKind::AudioWaveform => "audio-waveform-source",
            _ => "audio-levels-source",
        }));
    }
}
