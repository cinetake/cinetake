use super::*;

#[test]
fn leaving_preview_restores_the_original_native_fullscreen_state() {
    for original in [None, Some(false), Some(true)] {
        let mut state = State::default();
        assert!(matches!(
            state.begin(original),
            Some(egui::ViewportCommand::Fullscreen(true))
        ));
        assert!(state.is_open());
        assert!(
            state.begin(Some(true)).is_none(),
            "reentry must not replace the saved state"
        );
        assert!(
            matches!(state.end(), Some(egui::ViewportCommand::Fullscreen(value)) if value == original.unwrap_or(false))
        );
        assert!(!state.is_open());
        assert!(
            state.owns_frame(),
            "exit does not release queued edits in this frame"
        );
        assert!(state.end().is_none());
        state.begin_frame();
        assert!(!state.owns_frame());
    }
}

#[test]
fn review_mode_only_accepts_transport_exit_and_close_commands() {
    for action in [
        Action::PlayPause,
        Action::GotoStart,
        Action::GotoEnd,
        Action::PrevFrame,
        Action::NextFrame,
        Action::FullscreenPreview,
        Action::Quit,
    ] {
        assert!(permitted(action), "{action:?}");
    }
    for action in [
        Action::Undo,
        Action::Redo,
        Action::Delete,
        Action::Split,
        Action::Paste,
        Action::Duplicate,
        Action::ImportMedia,
        Action::NewProject,
        Action::SaveProject,
        Action::Record,
        Action::AddMarker,
        Action::AddClipMarker,
    ] {
        assert!(!permitted(action), "{action:?}");
    }
}
