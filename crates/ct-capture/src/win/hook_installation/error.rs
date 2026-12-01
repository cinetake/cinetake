//! Typed input-hook startup diagnostics; application text is localized by the UI.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputHookKind {
    Mouse,
    Keyboard,
}

impl std::fmt::Display for InputHookKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Mouse => "mouse",
            Self::Keyboard => "keyboard",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum InputHookError {
    #[error("{kind} input hook installation failed (Windows error {code})")]
    Install { kind: InputHookKind, code: u32 },
    #[error("the input hook worker stopped before reporting readiness")]
    WorkerStopped,
}
