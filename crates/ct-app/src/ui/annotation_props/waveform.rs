//! Display windows use the same guarded edit for Properties and the palette.

use crate::EditorApp;
use crate::ui::annotations::commands::Command;
use crate::ui::widgets::ComboBoxExt as _;
use ct_i18n::tr;
use ct_model::annotation::{AnnotationKind, WaveformDisplayWindow};
use ct_model::{Annotation, ClipId};
use egui::{ComboBox, Ui};

fn duration_label(window: WaveformDisplayWindow) -> String {
    ct_i18n::tr!(
        "audio-waveform-window-value",
        duration = i64::from(window.millis())
    )
}

pub(super) fn show(ui: &mut Ui, app: &mut EditorApp, id: ClipId, annotation: &Annotation) {
    if annotation.kind != AnnotationKind::AudioWaveform {
        return;
    }
    let enabled = ui.is_enabled();
    let label = tr("audio-waveform-window");
    ui.label(&label);
    let mut selected = annotation.waveform_window_ms;
    let response = ComboBox::from_id_salt(("waveform_window", app.doc.instance_id(), id))
        .selected_text(duration_label(selected))
        .width(ui.available_width())
        .show_choices(ui, |ui| {
            for window in WaveformDisplayWindow::ALL {
                ui.selectable_value(&mut selected, window, duration_label(window));
            }
        });
    crate::ui::widgets::accessible_name(&response.response, &label);
    if enabled
        && selected != annotation.waveform_window_ms
        && app.state.selection.as_slice() == [id]
    {
        Command::SetWaveformWindow(selected).execute(app);
    }
}
