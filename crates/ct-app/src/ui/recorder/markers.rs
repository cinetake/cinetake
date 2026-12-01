//! Recording-marker controls and feedback, independent of capture hardware.
use ct_i18n::tr;
use ct_model::Time;
use egui::{RichText, Ui};
use egui_phosphor::regular as icon;

#[derive(Default)]
pub(super) struct Feedback {
    pub count: u64,
    pub error: Option<String>,
}

impl Feedback {
    pub fn accept(&mut self, result: std::io::Result<Option<Time>>) {
        match result {
            Ok(Some(_)) => self.count += 1,
            Ok(None) => {}
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    pub fn show(&self, ui: &mut Ui) {
        ui.label(ct_i18n::tr!(
            "recorder-marker-count",
            count = self.count as i64
        ));
        if let Some(error) = &self.error {
            ui.colored_label(
                crate::theme::brand::PLAYHEAD,
                tr("recorder-marker-not-saved"),
            )
            .on_hover_text(ct_i18n::tr!("recorder-marker-failed", error = error));
        }
    }
}

pub(super) fn button(ui: &mut Ui, paused: bool, shortcut: &str, registered: bool) -> bool {
    let label = tr("recorder-marker-add");
    let hint = if paused {
        tr("recorder-marker-paused")
    } else if registered {
        format!("{label} ({shortcut})")
    } else {
        label.clone()
    };
    let response = ui.add_enabled(
        !paused,
        egui::Button::new(RichText::new(icon::FLAG).size(16.0)),
    );
    crate::ui::widgets::accessible_name(&response, &label);
    response.on_hover_text(hint).clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::{NodeT, Queryable};

    #[test]
    fn only_persisted_markers_increment_feedback_and_errors_survive_later_success() {
        let mut feedback = Feedback::default();
        feedback.accept(Ok(None));
        feedback.accept(Err(std::io::Error::other("disk full")));
        assert_eq!(feedback.count, 0);
        feedback.accept(Ok(Some(Time::from_seconds(1.0))));
        assert_eq!(feedback.count, 1);
        assert_eq!(feedback.error.as_deref(), Some("disk full"));
    }

    #[test]
    fn marker_button_is_accessible_and_disabled_when_paused() {
        let mut h = egui_kittest::Harness::builder().build_ui_state(
            |ui, state: &mut (bool, usize)| {
                if button(ui, state.0, "Ctrl+F8", true) {
                    state.1 += 1;
                }
            },
            (true, 0),
        );
        h.run();
        let label = tr("recorder-marker-add");
        assert!(h.get_by_label(&label).accesskit_node().is_disabled());
        h.state_mut().0 = false;
        h.run();
        h.get_by_label(&label).click();
        h.run();
        assert_eq!(h.state().1, 1);
    }
}
