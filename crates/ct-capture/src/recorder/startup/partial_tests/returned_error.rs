//! A returned hook error through the real mux owner and original session boundary.

use super::*;
use crate::win::{InputHookError, InputHookKind};

#[test]
fn returned_hook_errors_close_the_encoder_and_keep_existing_header_evidence() {
    for error in [
        InputHookError::Install {
            kind: InputHookKind::Mouse,
            code: 5,
        },
        InputHookError::Install {
            kind: InputHookKind::Keyboard,
            code: 1428,
        },
        InputHookError::WorkerStopped,
    ] {
        let (mut running, session) = Running::with_startup_session("returned-hook-error");
        let handle = running.encoder.take().unwrap();
        let result = assemble(running.clock.clone(), running.stop.clone(), handle, |_| {
            Err::<(), _>(RecorderError::InputHook(error))
        });
        // A paused startup clock alone is not evidence of Stop. Resume cannot
        // reopen a clock frozen by the provisional encoder owner.
        running.clock.resume();
        let frozen_before_rescue = running.clock.is_paused();
        let media_before = std::fs::read(&session.paths().media);
        let cursor_before = std::fs::read(&session.paths().cursor);
        let result = complete(&session, result);
        let media_after = std::fs::read(&session.paths().media);
        let cursor_after = std::fs::read(&session.paths().cursor);
        // Observe the encoder's lease only after releasing the real caller's
        // separate owner; do not substitute an abandoned/reclaimed Session.
        drop(session);
        let before = running.snapshot();
        let rescued = running.rescue();

        assert!(matches!(result, Err(RecorderError::InputHook(actual)) if actual == error));
        assert_eq!(rescued, Ok(0));
        assert_eq!(
            before.terminal,
            Some(Ok(0)),
            "encoder ended only during rescue"
        );
        assert!(!before.cursor_retained && !before.lease_held);
        assert!(before.stopping && frozen_before_rescue);
        let media_before = media_before.unwrap();
        let cursor_before = cursor_before.unwrap();
        assert!(!media_before.is_empty() && !cursor_before.is_empty());
        assert_eq!(media_after.unwrap(), media_before);
        assert_eq!(cursor_after.unwrap(), cursor_before);
        running.assert_recovery_retained();
        running.clean();
    }
}
