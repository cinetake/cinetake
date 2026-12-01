//! Device catalog transitions never enumerate or open hardware.
use super::*;

fn catalog() -> NarrationState {
    NarrationState::from_devices(vec!["Chosen".into(), "Other".into()], Some("Other".into()))
}

#[test]
fn all_devices_removed_retains_the_explicit_selection_until_it_returns() {
    let mut state = catalog();
    state.select_microphone(Some("Chosen".into()));
    assert!(state.microphone_available());
    state.apply_catalog(Vec::new(), None);
    assert_eq!(state.microphone.as_deref(), Some("Chosen"));
    assert_eq!(state.missing_microphone(), Some("Chosen"));
    assert!(!state.microphone_available());
    assert!(!state.has_microphones());
    state.apply_catalog(vec!["Chosen".into()], Some("Chosen".into()));
    assert_eq!(state.microphone.as_deref(), Some("Chosen"));
    assert_eq!(state.missing_microphone(), None);
    assert!(state.microphone_available());
    assert!(state.monitor.is_none());
    assert!(state.session.is_none());
}

#[test]
fn choosing_default_is_explicit_and_requires_that_default_in_the_catalog() {
    let mut state = catalog();
    state.select_microphone(Some("Absent".into()));
    assert!(!state.microphone_available());
    state.select_microphone(None);
    assert!(state.microphone_available());
    assert_eq!(state.missing_microphone(), None);
    state.apply_catalog(vec!["Chosen".into()], Some("Absent default".into()));
    assert!(!state.microphone_available());
    state.apply_catalog(vec!["Chosen".into()], None);
    assert!(!state.microphone_available());
    state.select_microphone(Some("Chosen".into()));
    assert!(state.microphone_available());
    assert!(state.monitor.is_none());
}

#[test]
fn default_selection_follows_a_new_catalog_without_choosing_a_named_device() {
    let mut state = catalog();
    state.apply_catalog(vec!["New default".into()], Some("New default".into()));
    assert_eq!(state.microphone, None);
    assert!(state.microphone_available());
    assert_eq!(state.missing_microphone(), None);
    assert!(state.monitor.is_none());
}

#[test]
fn changing_selection_or_refreshing_catalog_resets_only_meter_state() {
    let mut state = catalog();
    state.level = 0.8;
    state.monitor = Some(Monitor {
        microphone: None,
        capture: None,
    });
    state.select_microphone(Some("Chosen".into()));
    assert!(state.monitor.is_none());
    assert_eq!(state.level, 0.0);
    state.level = 0.6;
    state.monitor = Some(Monitor {
        microphone: Some("Chosen".into()),
        capture: None,
    });
    state.apply_catalog(vec!["Other".into()], Some("Other".into()));
    assert!(state.monitor.is_none());
    assert_eq!(state.level, 0.0);
    assert_eq!(state.microphone.as_deref(), Some("Chosen"));
    assert!(!state.microphone_available());
    assert!(state.mute_timeline);
}
