//! Readiness queries against hidden windows owned only by this test thread.

use std::io::{self, Write};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_MINIMIZE, WS_POPUP,
};

use super::{WindowTargetError, check};

// An HWND is a raw pointer, so this guard cannot be sent to another test thread.
// All destruction stays on the thread that created the exact owned window.
struct OwnedWindow(HWND);

impl OwnedWindow {
    fn create(minimized: bool) -> io::Result<Self> {
        // SAFETY: null asks only for this process's executable module.
        let module = unsafe { GetModuleHandleW(null()) };
        if module.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: STATIC is a built-in system class. Both strings are static UTF-16;
        // no parent, owner, callback or user data is supplied. Omitting WS_VISIBLE
        // keeps this window hidden, including when it is initially minimized.
        let handle = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                windows_sys::w!("STATIC"),
                windows_sys::w!("Hidden readiness fixture"),
                WS_POPUP | if minimized { WS_MINIMIZE } else { 0 },
                0,
                0,
                16,
                16,
                null_mut(),
                null_mut(),
                module,
                null(),
            )
        };
        if handle.is_null() {
            Err(io::Error::last_os_error())
        } else {
            // Install the guard before any assertions can unwind.
            Ok(Self(handle))
        }
    }

    fn assert_owned_and_hidden(&self, minimized: bool) {
        let mut process = 0;
        // SAFETY: this guard retains its own live HWND throughout these queries.
        unsafe {
            assert_eq!(
                GetWindowThreadProcessId(self.0, &mut process),
                GetCurrentThreadId()
            );
            assert_eq!(process, std::process::id());
            assert_eq!(IsWindowVisible(self.0), 0);
            assert_eq!(IsIconic(self.0) != 0, minimized);
        }
    }

    fn destroy(&mut self) -> io::Result<()> {
        if self.0.is_null() {
            return Ok(());
        }
        // SAFETY: only this guard's exact HWND is destroyed, on its creating
        // thread. The fixture has no children or owned windows.
        if unsafe { DestroyWindow(self.0) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // Never retry a successful destruction with a potentially reused HWND.
        self.0 = null_mut();
        Ok(())
    }
}

impl Drop for OwnedWindow {
    fn drop(&mut self) {
        if let Err(error) = self.destroy() {
            // Preserve an existing assertion panic even if stderr is unavailable.
            let _ = writeln!(io::stderr(), "hidden readiness fixture cleanup: {error}");
        }
    }
}

#[test]
fn native_hidden_owned_windows_report_ready_minimized_and_missing() -> io::Result<()> {
    let mut ready = OwnedWindow::create(false)?;
    let mut minimized = OwnedWindow::create(true)?;
    ready.assert_owned_and_hidden(false);
    minimized.assert_owned_and_hidden(true);
    assert_ne!(ready.0, minimized.0);

    let ready_handle = ready.0 as usize;
    let minimized_handle = minimized.0 as usize;
    assert_eq!(check(ready_handle), Ok(()));
    assert_eq!(check(minimized_handle), Err(WindowTargetError::Minimized));
    assert_eq!(check(0), Err(WindowTargetError::Missing));

    ready.destroy()?;
    assert_eq!(check(ready_handle), Err(WindowTargetError::Missing));
    minimized.destroy()?;
    assert_eq!(check(minimized_handle), Err(WindowTargetError::Missing));
    Ok(())
}
