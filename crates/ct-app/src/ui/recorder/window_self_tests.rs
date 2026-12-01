//! Device catalogs only: no HWND operations, capture or device enumeration.
use super::*;

const OWNER: usize = 101;
const OTHER_INSTANCE: usize = 202;

fn dialog(selected: Option<usize>) -> RecorderDialog {
    let defaults = crate::settings::RecordingDefaults {
        source: crate::settings::RecordingSource::Window,
        microphone: false,
        system_audio: false,
        camera: false,
        ..Default::default()
    };
    let mut dialog = RecorderDialog::from_devices(
        &defaults,
        Vec::new(),
        vec![
            WindowInfo {
                handle: OWNER,
                title: "Same editor title".into(),
                process: "same-editor.exe".into(),
            },
            WindowInfo {
                handle: OTHER_INSTANCE,
                title: "Same editor title".into(),
                process: "same-editor.exe".into(),
            },
            WindowInfo {
                handle: 303,
                title: "Another window".into(),
                process: "another.exe".into(),
            },
        ],
        Vec::new(),
        WebcamSetup::from_devices(&defaults, Vec::new()),
    );
    dialog.window = selected;
    dialog
}

fn catalog(dialog: &RecorderDialog) -> Vec<(usize, String, String)> {
    dialog
        .windows
        .iter()
        .map(|window| (window.handle, window.title.clone(), window.process.clone()))
        .collect()
}

#[test]
fn own_selected_window_is_removed_and_cannot_start_but_identical_other_instance_remains() {
    let mut dialog = dialog(Some(OWNER));
    assert!(matches!(
        dialog.settings(PathBuf::new()).unwrap().source,
        CaptureSource::Window(OWNER)
    ));
    dialog.exclude_owner_window(Some(OWNER));
    assert_eq!(dialog.window, None);
    assert!(dialog.settings(PathBuf::new()).is_none());
    assert_eq!(
        dialog
            .windows
            .iter()
            .map(|window| window.handle)
            .collect::<Vec<_>>(),
        [OTHER_INSTANCE, 303]
    );
    assert_eq!(dialog.windows[0].title, "Same editor title");
    assert_eq!(dialog.windows[0].process, "same-editor.exe");
}

#[test]
fn selected_other_instance_survives_exact_owner_filtering() {
    let mut dialog = dialog(Some(OTHER_INSTANCE));
    dialog.exclude_owner_window(Some(OWNER));
    assert_eq!(dialog.window, Some(OTHER_INSTANCE));
    assert!(matches!(
        dialog.settings(PathBuf::new()).unwrap().source,
        CaptureSource::Window(OTHER_INSTANCE)
    ));
    assert_eq!(
        dialog
            .windows
            .iter()
            .map(|window| window.handle)
            .collect::<Vec<_>>(),
        [OTHER_INSTANCE, 303]
    );
    let once = catalog(&dialog);
    dialog.exclude_owner_window(Some(OWNER));
    assert_eq!(catalog(&dialog), once);
}

#[test]
fn unknown_owner_does_not_guess_from_window_title_or_process() {
    let mut dialog = dialog(Some(OWNER));
    let before = catalog(&dialog);
    dialog.exclude_owner_window(None);
    assert_eq!(catalog(&dialog), before);
    assert_eq!(dialog.window, Some(OWNER));
    assert!(matches!(
        dialog.settings(PathBuf::new()).unwrap().source,
        CaptureSource::Window(OWNER)
    ));
}
