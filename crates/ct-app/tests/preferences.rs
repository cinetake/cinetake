//! Persisted preference compatibility before runtime/UI wiring.
use ct_app::settings::Settings;
use serde_json::json;

#[test]
fn old_settings_receive_defaults_without_losing_existing_choices() {
    let settings: Settings =
        serde_json::from_value(json!({"theme":"Light", "show_tools":false})).unwrap();
    assert_eq!(settings.theme, ct_app::settings::ThemeChoice::Light);
    assert!(!settings.show_tools);
    assert!(settings.show_properties);
    assert_eq!(settings.shortcuts, Settings::default().shortcuts);
}

#[test]
fn paths_recording_and_performance_survive_settings_roundtrip() {
    let values = json!({
        "paths": {"recordings":"recordings", "media_cache":"cache"},
        "recording": {"fps":60, "microphone":false, "system_audio":false,
            "keystrokes":true, "countdown":false, "hardware":false},
        "performance": {"preview_quality":"Half", "filmstrips":false, "cache_limit_mib":128}
    });
    let settings: Settings = serde_json::from_value(values.clone()).unwrap();
    let saved = serde_json::to_value(&settings).unwrap();
    for section in ["paths", "recording", "performance"] {
        for (key, value) in values[section].as_object().unwrap() {
            assert_eq!(&saved[section][key], value, "{section}.{key}");
        }
    }
}

#[test]
fn preference_update_keeps_current_unrelated_settings() {
    let original = json!({"theme":"Light", "recent_projects":["latest.ctproj"],
        "show_tools":false, "paths":{"recordings":"chosen"}});
    let settings: Settings = serde_json::from_value(original).unwrap();
    let saved = serde_json::to_value(settings).unwrap();
    assert_eq!(saved["recent_projects"], json!(["latest.ctproj"]));
    assert_eq!(saved["show_tools"], false);
    assert_eq!(saved["paths"]["recordings"], "chosen");
}

#[test]
fn default_new_sections_are_omitted_and_invalid_drafts_cannot_apply() {
    let settings = Settings::default();
    let saved = serde_json::to_value(&settings).unwrap();
    for section in ["paths", "recording", "performance"] {
        assert!(saved.get(section).is_none());
    }
    let mut draft = ct_app::preferences::Draft::from_settings(&settings);
    draft.recording.fps = 0;
    assert!(!draft.valid());
    draft.recording.fps = 30;
    draft.performance.cache_limit_mib = u32::MAX;
    assert!(!draft.valid());
    draft.performance.cache_limit_mib = 0;
    assert!(draft.valid());
    assert!(ct_app::preferences::cache_config(&draft.merge(&settings), true).is_none());
}

#[test]
fn draft_roundtrip_keeps_all_five_recording_rates_and_unrelated_input_choices() {
    use ct_app::preferences::Draft;
    let original = Settings::default();
    for fps in [15, 24, 30, 60, 120] {
        let mut draft = Draft::from_settings(&original);
        draft.recording.fps = fps;
        draft.recording.microphone = false;
        draft.recording.hardware = false;
        assert!(draft.valid(), "cannot save requested {fps} fps");
        let saved = serde_json::to_vec(&draft.merge(&original)).unwrap();
        let loaded: Settings = serde_json::from_slice(&saved).unwrap();
        assert_eq!(loaded.recording, draft.recording);
    }
    for fps in [0, 13, 119, 241, u32::MAX] {
        let mut draft = Draft::from_settings(&original);
        draft.recording.fps = fps;
        assert!(!draft.valid(), "{fps} is not a recording preference");
    }
}
