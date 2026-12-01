//! Registry baseline uses existing labels and never opens a microphone.
#![cfg(windows)]
use ct_app::{EditorApp, palette_commands, settings::Settings};

#[test]
fn narration_controls_are_discoverable_without_opening_hardware() {
    let ctx = egui::Context::default();
    let app = EditorApp::new(
        &ctx,
        Settings {
            language: Some(ct_i18n::Language::English),
            ..Settings::default()
        },
        None,
        None,
    );
    let labels: Vec<_> = palette_commands::all()
        .into_iter()
        .map(|command| command.label())
        .collect();
    for label in [
        "Record narration",
        "Stop narration",
        "Refresh devices",
        "Mute the timeline while recording",
    ] {
        assert!(
            labels
                .iter()
                .any(|name| name == label || name.ends_with(&format!(": {label}"))),
            "narration drawer operation missing from command palette: {label}"
        );
    }
    assert!(!ct_app::ui::narration::in_progress(&app));
    assert!(
        !app.state.narration.has_microphones(),
        "querying commands does not enumerate or open devices"
    );
    assert!(!app.doc.is_dirty());
}
