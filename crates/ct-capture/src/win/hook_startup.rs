//! Keep input routing adjacent to the actual hook worker entry point.

use super::{HookSink, InputEvent};
use crossbeam_channel::Sender;

pub(super) fn prepare<'a, T>(
    slot: &'a HookSink,
    tx: Sender<InputEvent>,
    keys: bool,
    run: impl FnOnce() -> T + 'a,
) -> impl FnOnce() -> T + 'a {
    move || {
        if let Ok(mut guard) = slot.lock() {
            *guard = Some((tx, keys));
        } else {
            // Preserve best-effort startup without retaining an unusable sender.
            drop(tx);
        }
        run()
    }
}

#[cfg(test)]
mod tests;
