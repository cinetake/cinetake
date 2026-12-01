//! Requested hook installation and readiness use one owned worker boundary.

use super::super::{HookSink, InputHookError, InputHookKind};
use std::sync::mpsc::Receiver;
use std::thread::JoinHandle;

pub(super) fn run<H>(
    slot: &HookSink,
    keys: bool,
    open: impl FnMut(InputHookKind) -> Result<H, InputHookError>,
    identify: impl FnOnce() -> u32,
    acknowledge: impl FnOnce(Result<u32, InputHookError>) -> bool,
    pump: impl FnOnce(),
) {
    let mut routing = FailedRouting { slot, armed: true };
    let hooks = match install_requested(keys, open) {
        Ok(hooks) => hooks,
        Err(error) => {
            drop(routing);
            acknowledge(Err(error));
            return;
        }
    };
    if acknowledge(Ok(identify())) {
        routing.armed = false;
        pump();
    }
    drop(hooks);
}

fn install_requested<H>(
    keys: bool,
    mut open: impl FnMut(InputHookKind) -> Result<H, InputHookError>,
) -> Result<(Option<H>, Option<H>), InputHookError> {
    let mouse = open(InputHookKind::Mouse)?;
    let keyboard = if keys {
        Some(open(InputHookKind::Keyboard)?)
    } else {
        None
    };
    Ok((Some(mouse), keyboard))
}

struct FailedRouting<'a> {
    slot: &'a HookSink,
    armed: bool,
}

impl Drop for FailedRouting<'_> {
    fn drop(&mut self) {
        if self.armed
            && let Ok(mut slot) = self.slot.lock()
        {
            *slot = None;
        }
    }
}

pub(super) fn accept(
    thread: JoinHandle<()>,
    ready: Receiver<Result<u32, InputHookError>>,
) -> Result<(JoinHandle<()>, u32), InputHookError> {
    let error = match ready.recv() {
        Ok(Ok(thread_id)) => return Ok((thread, thread_id)),
        Ok(Err(error)) => error,
        Err(_) => InputHookError::WorkerStopped,
    };
    // Failure paths leave the worker without entering its message loop. Finish
    // its owned cleanup before returning the original startup error.
    let _ = thread.join();
    Err(error)
}

#[cfg(test)]
mod tests;
