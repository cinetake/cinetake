//! Read-only readiness of a chosen window; never restores or changes it.

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum WindowTargetError {
    #[error("the selected window no longer exists")]
    Missing,
    #[error("the selected window is minimized")]
    Minimized,
}

/// Queries only the exact HWND selected by the user.
pub fn check(handle: usize) -> Result<(), WindowTargetError> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindow};
    // SAFETY: these are read-only HWND queries. Invalid handles cannot capture content.
    unsafe {
        if IsWindow(handle as _) == 0 {
            return Err(WindowTargetError::Missing);
        }
        if IsIconic(handle as _) != 0 {
            return Err(WindowTargetError::Minimized);
        }
        // A close between the two queries must not turn a vanished target into Ready.
        if IsWindow(handle as _) == 0 {
            return Err(WindowTargetError::Missing);
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "window_target/native_tests.rs"]
mod native_tests;
