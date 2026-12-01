use super::{DrawingCommand, DrawingControls, DrawingTool};
use crate::ui::widgets::accessible_name;
use ct_i18n::tr;
use egui::{Color32, RichText, Ui};

pub(super) const COLORS: [([u8; 4], &str); 5] = [
    ([255, 65, 70, 255], "recorder-draw-red"),
    ([255, 225, 40, 255], "recorder-draw-yellow"),
    ([60, 205, 120, 255], "recorder-draw-green"),
    ([55, 150, 255, 255], "recorder-draw-blue"),
    ([255, 255, 255, 255], "recorder-draw-white"),
];
pub(super) fn show(ui: &mut Ui, state: &mut DrawingControls, paused: bool) {
    ui.separator();
    ui.add_enabled_ui(!paused, |ui| {
        ui.horizontal_wrapped(|ui| {
            for tool in [
                None,
                Some(DrawingTool::Pen),
                Some(DrawingTool::Arrow),
                Some(DrawingTool::Rectangle),
                Some(DrawingTool::Highlight),
                Some(DrawingTool::Pixelate),
            ] {
                let command = DrawingCommand::Mode(tool);
                if ui
                    .selectable_label(state.tool == tool, tr(command.label_id()))
                    .clicked()
                {
                    state.apply(command, paused);
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (index, (color, label)) in COLORS.iter().enumerate() {
                let text = if state.color == index { "●" } else { "○" };
                let response = ui.button(RichText::new(text).size(22.0).color(
                    Color32::from_rgba_unmultiplied(color[0], color[1], color[2], color[3]),
                ));
                accessible_name(&response, &tr(label));
                if response.on_hover_text(tr(label)).clicked() {
                    state.color = index;
                }
            }
            let label = tr("recorder-draw-width");
            ui.label(&label);
            let response = ui.add(
                egui::DragValue::new(&mut state.width)
                    .range(1.0..=64.0)
                    .suffix(" px"),
            );
            accessible_name(&response, &label);
            let label = tr("recorder-draw-block");
            ui.label(&label);
            let response = ui.add(
                egui::DragValue::new(&mut state.block)
                    .range(2.0..=200.0)
                    .suffix(" px"),
            );
            accessible_name(&response, &label);
        });
        ui.horizontal_wrapped(|ui| {
            for command in [DrawingCommand::UndoLast, DrawingCommand::HideAll] {
                if ui
                    .add_enabled(
                        state.can_apply(command),
                        egui::Button::new(tr(command.label_id())),
                    )
                    .clicked()
                {
                    state.apply(command, paused);
                }
            }
        });
    });
    ui.label(tr(if paused {
        "recorder-draw-paused"
    } else {
        "recorder-draw-hint"
    }));
    if let Some(error) = &state.error {
        ui.colored_label(crate::theme::brand::PLAYHEAD, tr("recorder-draw-failed"))
            .on_hover_text(error);
    }
}
