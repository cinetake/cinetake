//! Localized input-hook startup errors, with a device-free translation seam.

use ct_capture::win::{InputHookError, InputHookKind};
use ct_i18n::Translator;

pub(super) fn text(error: InputHookError, translator: &Translator) -> String {
    match error {
        InputHookError::Install { kind, code } => {
            let key = match kind {
                InputHookKind::Mouse => "recorder-hook-mouse-failed",
                InputHookKind::Keyboard => "recorder-hook-keyboard-failed",
            };
            // Preserve the exact native diagnostic number without locale grouping.
            let values = [("code", ct_i18n::Value::from(code.to_string()))]
                .into_iter()
                .collect();
            translator.format(key, Some(&values))
        }
        InputHookError::WorkerStopped => translator.format("recorder-hook-worker-stopped", None),
    }
}

#[cfg(test)]
#[path = "input_hook_error/tests.rs"]
mod tests;
