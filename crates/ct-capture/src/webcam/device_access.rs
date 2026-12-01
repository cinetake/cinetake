//! Serialize source lifetimes for one device within this process.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, TryLockError, Weak};
use std::time::Duration;

type Gate = Mutex<()>;
type Gates = HashMap<String, Weak<Gate>>;
static DEVICES: OnceLock<Mutex<Gates>> = OnceLock::new();
const RETRY: Duration = Duration::from_millis(20);

fn device_gate(device: &str) -> Arc<Gate> {
    let mut devices = DEVICES
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    devices.retain(|_, gate| gate.strong_count() != 0);
    if let Some(gate) = devices.get(device).and_then(Weak::upgrade) {
        return gate;
    }
    let gate = Arc::new(Mutex::new(()));
    devices.insert(device.to_owned(), Arc::downgrade(&gate));
    gate
}

/// Runs on the camera worker. The permit covers opening, reads and source Drop.
/// False means cancellation won before admission; an admitted native call cannot
/// be interrupted. No UI thread or global registry lock waits for the source.
pub(super) fn run(device: &str, stop: &AtomicBool, work: impl FnOnce()) -> bool {
    let gate = device_gate(device);
    loop {
        if stop.load(Ordering::Relaxed) {
            return false;
        }
        let permit = match gate.try_lock() {
            Ok(permit) => permit,
            // Source work has unwound before a poisoned permit is available.
            // This orders cleanup attempts; it cannot promise driver recovery.
            Err(TryLockError::Poisoned(error)) => error.into_inner(),
            Err(TryLockError::WouldBlock) => {
                std::thread::sleep(RETRY);
                continue;
            }
        };
        if stop.load(Ordering::Relaxed) {
            return false;
        }
        work();
        drop(permit);
        return true;
    }
}
