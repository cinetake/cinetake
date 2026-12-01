use ct_capture::ScreenCadence;
use egui::Ui;

pub(super) fn show(
    ui: &mut Ui,
    cadence: ScreenCadence,
    translator: &ct_i18n::Translator,
) -> Option<egui::Response> {
    let (id, fps) = match cadence {
        ScreenCadence::Default => return None,
        ScreenCadence::Requested(fps) => ("recorder-fps-requested", fps),
        ScreenCadence::OutputOnly(fps) => ("recorder-fps-output-only", fps),
    };
    let args = [("fps", ct_i18n::Value::from(i64::from(fps)))]
        .into_iter()
        .collect();
    Some(ui.label(translator.format(id, Some(&args))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable};

    #[test]
    fn recording_bar_distinguishes_a_requested_interval_from_the_system_fallback() {
        use ct_i18n::{Language, Translator};
        for language in [Language::English, Language::German, Language::Russian] {
            let translator = Translator::new(language);
            let args = [("fps", ct_i18n::Value::from(120_i64))]
                .into_iter()
                .collect();
            let requested = translator.format("recorder-fps-requested", Some(&args));
            let fallback = translator.format("recorder-fps-output-only", Some(&args));
            assert!(requested.contains("120") && fallback.contains("120"));
            assert_ne!(requested, fallback);
            let width = super::super::BAR_SIZE[0] - 2.0 * f32::from(super::super::BAR_MARGIN);
            let mut h = Harness::builder()
                .with_size(egui::vec2(width, 128.0))
                .build_ui_state(
                    move |ui, state: &mut ScreenCadence| {
                        let _ = show(ui, *state, &translator);
                    },
                    ScreenCadence::Default,
                );
            h.run();
            assert!(h.query_by_label(&requested).is_none());
            assert!(h.query_by_label(&fallback).is_none());
            *h.state_mut() = ScreenCadence::Requested(120);
            h.run();
            let rect = h.get_by_label(&requested).rect();
            assert!(rect.left() >= 0.0 && rect.right() <= width && rect.height() > 0.0);
            assert!(h.query_by_label(&fallback).is_none());
            *h.state_mut() = ScreenCadence::OutputOnly(120);
            h.run();
            let rect = h.get_by_label(&fallback).rect();
            assert!(rect.left() >= 0.0 && rect.right() <= width && rect.height() > 0.0);
            assert!(h.query_by_label(&requested).is_none());
        }
    }
}
