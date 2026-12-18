//! Temporary physical placement of the application's own root window. No screen
//! pixels are read: the UI paints a translucent selection surface over the desktop.

use windows_sys::Win32::{
    Foundation::{GetLastError, HWND, RECT, SetLastError},
    System::Threading::GetCurrentProcessId,
    UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GWL_STYLE, GetWindowLongPtrW, GetWindowPlacement, GetWindowRect,
        GetWindowThreadProcessId, HWND_NOTOPMOST, HWND_TOPMOST, SW_RESTORE, SWP_FRAMECHANGED,
        SWP_NOACTIVATE, SWP_SHOWWINDOW, SetWindowLongPtrW, SetWindowPlacement, SetWindowPos,
        ShowWindow, WINDOWPLACEMENT, WS_CAPTION, WS_CHILD, WS_EX_TOPMOST, WS_MAXIMIZE, WS_MINIMIZE,
        WS_POPUP, WS_THICKFRAME,
    },
};

/// Snapshot before changing egui transparency/fullscreen flags. `enter` may be
/// repeated after a DPI change. The UI calls `restore` after its restoration commands
/// have reached the native window, so later queued commands cannot undo this snapshot.
pub struct RegionOverlayWindow {
    hwnd: usize,
    placement: WINDOWPLACEMENT,
    outer: RECT,
    style: isize,
    exstyle: isize,
    pending_restore: bool,
}

impl RegionOverlayWindow {
    pub fn capture(hwnd: usize) -> Result<Self, String> {
        let window = own_window(hwnd)?;
        let mut placement = WINDOWPLACEMENT {
            length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        let mut outer = RECT::default();
        // SAFETY: the handle belongs to this process and both writable structures
        // live across their calls; WINDOWPLACEMENT has its required size initialized.
        unsafe {
            success(
                GetWindowPlacement(window, &mut placement),
                "GetWindowPlacement",
            )?;
            success(GetWindowRect(window, &mut outer), "GetWindowRect")?;
        }
        let style = window_style(window, GWL_STYLE)?;
        if style as u32 & WS_CHILD != 0 {
            return Err("region overlay requires a top-level application window".into());
        }
        let exstyle = window_style(window, GWL_EXSTYLE)?;
        outer_size(outer)?;
        Ok(Self {
            hwnd,
            placement,
            outer,
            style,
            exstyle,
            pending_restore: true,
        })
    }

    pub fn enter(&mut self, monitor: &crate::region::Monitor) -> Result<(), String> {
        super::selected_monitor(monitor)?;
        self.place(monitor.origin, monitor.size)
    }

    /// Window picking uses the entire virtual desktop, including negative origins.
    pub fn enter_desktop(&mut self, origin: [i32; 2], size: [u32; 2]) -> Result<(), String> {
        if super::desktop_bounds() != (origin, size) {
            return Err("display layout changed".into());
        }
        self.place(origin, size)
    }

    fn place(&mut self, origin: [i32; 2], size: [u32; 2]) -> Result<(), String> {
        let window = own_window(self.hwnd)?;
        let width = i32::try_from(size[0]).map_err(|error| error.to_string())?;
        let height = i32::try_from(size[1]).map_err(|error| error.to_string())?;
        self.pending_restore = true;
        let result = (|| {
            // SAFETY: only this application's checked top-level window is changed.
            // ShowWindow returns the previous visibility, not a success flag.
            unsafe {
                ShowWindow(window, SW_RESTORE);
            }
            set_style(window, GWL_STYLE, overlay_style(self.style))?;
            // SAFETY: the validated monitor uses physical desktop coordinates and
            // bounded positive i32 sizes; no foreign window is moved or activated.
            unsafe {
                success(
                    SetWindowPos(
                        window,
                        HWND_TOPMOST,
                        origin[0],
                        origin[1],
                        width,
                        height,
                        SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    ),
                    "SetWindowPos",
                )
            }
        })();
        if let Err(error) = result {
            return match self.restore() {
                Ok(()) => Err(error),
                Err(restore) => Err(format!("{error}; restoring window: {restore}")),
            };
        }
        Ok(())
    }

    pub fn restore(&mut self) -> Result<(), String> {
        if !self.pending_restore {
            return Ok(());
        }
        let window = own_window(self.hwnd)?;
        let [width, height] = outer_size(self.outer)?;
        set_style(window, GWL_STYLE, self.style)?;
        set_style(window, GWL_EXSTYLE, self.exstyle)?;
        let level = if self.exstyle as u32 & WS_EX_TOPMOST != 0 {
            HWND_TOPMOST
        } else {
            HWND_NOTOPMOST
        };
        // SAFETY: the saved geometry and placement came from this same application
        // window. WINDOWPLACEMENT preserves its original normal rectangle, show state
        // and restore-to-maximized flag (including mixed-DPI work-area coordinates).
        unsafe {
            success(
                SetWindowPos(
                    window,
                    level,
                    self.outer.left,
                    self.outer.top,
                    width,
                    height,
                    SWP_FRAMECHANGED | SWP_NOACTIVATE,
                ),
                "SetWindowPos restore",
            )?;
            success(
                SetWindowPlacement(window, &self.placement),
                "SetWindowPlacement",
            )?;
        }
        self.pending_restore = false;
        Ok(())
    }
}

impl Drop for RegionOverlayWindow {
    fn drop(&mut self) {
        if let Err(error) = self.restore() {
            log::warn!("restoring region selector window: {error}");
        }
    }
}

fn own_window(hwnd: usize) -> Result<HWND, String> {
    if hwnd == 0 {
        return Err("application window is unavailable".into());
    }
    let window = hwnd as HWND;
    let mut process = 0;
    // SAFETY: a possibly stale HWND is only queried; invalid handles return zero.
    let thread = unsafe { GetWindowThreadProcessId(window, &mut process) };
    // SAFETY: this call has no arguments and returns the running process identity.
    if thread == 0 || process != unsafe { GetCurrentProcessId() } {
        return Err("region selector can only change its own application's window".into());
    }
    Ok(window)
}

fn overlay_style(style: isize) -> isize {
    ((style as u32 & !(WS_CAPTION | WS_THICKFRAME | WS_MINIMIZE | WS_MAXIMIZE)) | WS_POPUP) as isize
}

fn outer_size(rect: RECT) -> Result<[i32; 2], String> {
    let width = rect.right.checked_sub(rect.left).filter(|value| *value > 0);
    let height = rect.bottom.checked_sub(rect.top).filter(|value| *value > 0);
    width
        .zip(height)
        .map(|(w, h)| [w, h])
        .ok_or_else(|| "application window geometry is invalid".into())
}

fn window_style(window: HWND, index: i32) -> Result<isize, String> {
    // SAFETY: caller checked window ownership. Zero is a valid style, so the
    // documented last-error distinction is required for Get/SetWindowLongPtrW.
    unsafe {
        SetLastError(0);
        let style = GetWindowLongPtrW(window, index);
        if style == 0 && GetLastError() != 0 {
            Err(std::io::Error::last_os_error().to_string())
        } else {
            Ok(style)
        }
    }
}

fn set_style(window: HWND, index: i32, style: isize) -> Result<(), String> {
    // SAFETY: caller checked ownership; the saved style or its borderless variant
    // changes only style bits, never a pointer or callback slot.
    unsafe {
        SetLastError(0);
        let previous = SetWindowLongPtrW(window, index, style);
        if previous == 0 && GetLastError() != 0 {
            Err(std::io::Error::last_os_error().to_string())
        } else {
            Ok(())
        }
    }
}

fn success(value: i32, operation: &str) -> Result<(), String> {
    if value != 0 {
        Ok(())
    } else {
        Err(format!("{operation}: {}", std::io::Error::last_os_error()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn borderless_overlay_preserves_unrelated_style_flags() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{WS_CLIPCHILDREN, WS_VISIBLE};
        let original =
            (WS_CAPTION | WS_THICKFRAME | WS_MAXIMIZE | WS_CLIPCHILDREN | WS_VISIBLE) as isize;
        let overlay = overlay_style(original) as u32;
        assert_eq!(overlay & (WS_CAPTION | WS_THICKFRAME | WS_MAXIMIZE), 0);
        assert_eq!(
            overlay & (WS_CLIPCHILDREN | WS_VISIBLE | WS_POPUP),
            WS_CLIPCHILDREN | WS_VISIBLE | WS_POPUP
        );
    }

    #[test]
    fn physical_restore_geometry_handles_negative_origins_and_refuses_overflow() {
        assert_eq!(
            outer_size(RECT {
                left: -2500,
                top: -100,
                right: -1220,
                bottom: 620
            })
            .unwrap(),
            [1280, 720]
        );
        assert!(
            outer_size(RECT {
                left: i32::MIN,
                top: 0,
                right: i32::MAX,
                bottom: 720
            })
            .is_err()
        );
        assert!(RegionOverlayWindow::capture(0).is_err());
    }
}
