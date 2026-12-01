//! Native input-hook handles stay on the thread that installs them.

mod error;
mod worker;
pub use error::{InputHookError, InputHookKind};

use super::{keyboard_proc, mouse_proc, sink};
use std::sync::mpsc::{Receiver, Sender};
use std::thread::JoinHandle;
use windows_sys::Win32::Foundation::{GetLastError, HMODULE};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetMessageW, HHOOK, MSG, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL, WH_MOUSE_LL,
};

pub(super) fn run(keys: bool, ready: Sender<Result<u32, InputHookError>>) {
    // SAFETY: the current process module is shared by both requested callbacks.
    let module = unsafe { GetModuleHandleW(std::ptr::null()) };
    worker::run(
        sink(),
        keys,
        move |kind| NativeHook::open(module, kind),
        // SAFETY: this queries only the current hook worker's identifier.
        || unsafe { GetCurrentThreadId() },
        move |result| ready.send(result).is_ok(),
        || {
            // SAFETY: this worker owns the hooks and their message loop.
            let mut message: MSG = unsafe { std::mem::zeroed() };
            while unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) } > 0 {}
        },
    );
}

pub(super) fn accept(
    thread: JoinHandle<()>,
    ready: Receiver<Result<u32, InputHookError>>,
) -> Result<(JoinHandle<()>, u32), InputHookError> {
    worker::accept(thread, ready)
}

struct NativeHook(HHOOK);

impl NativeHook {
    fn open(module: HMODULE, kind: InputHookKind) -> Result<Self, InputHookError> {
        // SAFETY: callbacks and module belong to this process. Only this worker
        // owns each returned hook and pumps the required thread message loop.
        let handle = unsafe {
            match kind {
                InputHookKind::Mouse => SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), module, 0),
                InputHookKind::Keyboard => {
                    SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), module, 0)
                }
            }
        };
        if handle.is_null() {
            // SAFETY: capture the failing call's error before cleanup or any
            // other native operation can replace this worker's last error.
            let code = unsafe { GetLastError() };
            Err(InputHookError::Install { kind, code })
        } else {
            Ok(Self(handle))
        }
    }
}

impl Drop for NativeHook {
    fn drop(&mut self) {
        // SAFETY: this non-null handle is owned only here, on its creator thread.
        // A cleanup failure must not replace the original installation error.
        unsafe { UnhookWindowsHookEx(self.0) };
    }
}
