use std::ffi::c_void;
use std::sync::{Arc, atomic::Ordering, mpsc};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{InvalidateRect, UpdateWindow};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWL_EXSTYLE,
    GWLP_USERDATA, GetWindowLongPtrW, GetWindowRect, IsIconic, IsWindowVisible, MSG, PM_REMOVE,
    PeekMessageW, PostQuitMessage, RegisterClassW, SW_SHOWNOACTIVATE, SetWindowLongPtrW,
    ShowWindow, TranslateMessage, UnregisterClassW, WM_CLOSE, WM_DESTROY, WM_ERASEBKGND,
    WM_NCCREATE, WM_NCDESTROY, WM_PAINT, WM_QUIT, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

use super::{Role, Shared, paint};

#[link(name = "user32")]
unsafe extern "system" {
    fn SetThreadDpiAwarenessContext(context: *mut c_void) -> *mut c_void;
}
#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmFlush() -> i32;
    fn DwmGetWindowAttribute(hwnd: HWND, attribute: u32, value: *mut c_void, bytes: u32) -> i32;
}

struct Dpi(*mut c_void);
impl Drop for Dpi {
    fn drop(&mut self) {
        // SAFETY: restores only the context returned for this same fixture thread.
        unsafe {
            SetThreadDpiAwarenessContext(self.0);
        }
    }
}

pub(super) fn flush_presentation() -> Result<(), String> {
    // SAFETY: waits for compositor progress; it reads no screen pixels.
    if unsafe { DwmFlush() } < 0 {
        Err("DWM flush failed".into())
    } else {
        Ok(())
    }
}

/// Query physical rectangles under the same DPI context used by the owners.
/// Only this caller thread's context changes, and the guard restores it.
pub(super) fn physical_geometry(handle: usize) -> Result<crate::coverage::Geometry, String> {
    let previous = unsafe { SetThreadDpiAwarenessContext((-4isize) as *mut c_void) };
    if previous.is_null() {
        return Err("physical rectangle DPI context unavailable".into());
    }
    let _dpi = Dpi(previous);
    let hwnd = handle as HWND;
    let mut rect = windows_sys::Win32::Foundation::RECT::default();
    // SAFETY: the fixture owners retain both HWNDs through this query. No screen
    // pixels, foreign window metadata, or activation state is requested.
    unsafe {
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return Err("owned physical rectangle query failed".into());
        }
        // DWMWA_CLOAKED returns a DWORD bitmask. WS_VISIBLE alone does not
        // establish compositor visibility, for example on a virtual desktop.
        let mut cloaked = 0_u32;
        if DwmGetWindowAttribute(hwnd, 14, std::ptr::from_mut(&mut cloaked).cast(), 4) < 0 {
            return Err("owned DWM visibility query failed".into());
        }
        Ok(crate::coverage::Geometry {
            bounds: [rect.left, rect.top, rect.right, rect.bottom],
            visible: IsWindowVisible(hwnd) != 0,
            minimized: IsIconic(hwnd) != 0,
            cloaked: cloaked != 0,
            topmost: GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0,
        })
    }
}

pub(super) fn run(
    shared: Arc<Shared>,
    class: Vec<u16>,
    ready: mpsc::Sender<Result<(), String>>,
) -> Result<(), String> {
    let result = run_inner(&shared, &class, &ready);
    if let Err(error) = &result {
        let _ = ready.send(Err(error.clone()));
    }
    result
}

fn run_inner(
    shared: &Arc<Shared>,
    class: &[u16],
    ready: &mpsc::Sender<Result<(), String>>,
) -> Result<(), String> {
    // SAFETY: changes this dedicated window thread only, before HWND creation.
    let previous = unsafe { SetThreadDpiAwarenessContext((-4isize) as *mut c_void) };
    if previous.is_null() {
        return Err("per-monitor DPI context unavailable".into());
    }
    let _dpi = Dpi(previous);
    let module = unsafe { GetModuleHandleW(std::ptr::null()) };
    let description = WNDCLASSW {
        lpfnWndProc: Some(procedure),
        hInstance: module,
        lpszClassName: class.as_ptr(),
        ..Default::default()
    };
    // SAFETY: the class string and callback remain valid through unregistering.
    if unsafe { RegisterClassW(&description) } == 0 {
        return Err("could not register unique owned window class".into());
    }
    // SAFETY: only our new opaque, borderless, nonactivating window is created.
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_NOACTIVATE
                | WS_EX_TOOLWINDOW
                | if shared.role == Role::Cover {
                    WS_EX_TOPMOST
                } else {
                    0
                },
            class.as_ptr(),
            class.as_ptr(),
            WS_POPUP,
            64,
            64,
            crate::oracle::SIZE[0] as i32,
            crate::oracle::SIZE[1] as i32,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            module,
            Arc::as_ptr(shared) as *const c_void,
        )
    };
    let outcome = if hwnd.is_null() {
        Err("could not create owned window".to_owned())
    } else {
        shared.hwnd.store(hwnd as usize, Ordering::Release);
        if !shared.closing.load(Ordering::Acquire) {
            // SAFETY: no activation, foreground request or foreign-window changes.
            unsafe {
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                UpdateWindow(hwnd);
            }
            let _ = ready.send(Ok(()));
            let mut message = MSG::default();
            while !shared.closing.load(Ordering::Acquire) {
                while unsafe { PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) }
                    != 0
                {
                    if message.message == WM_QUIT {
                        shared.failed.store(true, Ordering::Release);
                        continue;
                    }
                    unsafe {
                        TranslateMessage(&message);
                        DispatchMessageW(&message);
                    }
                }
                if shared.hwnd.load(Ordering::Acquire) == 0 {
                    break;
                }
                if shared.requested.load(Ordering::Acquire)
                    != shared.painted.load(Ordering::Acquire)
                {
                    // All HWND mutations stay on its owner thread. No cross-thread
                    // WM_CLOSE or pattern messages can target a reused handle.
                    unsafe {
                        InvalidateRect(hwnd, std::ptr::null(), 0);
                        UpdateWindow(hwnd);
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        }
        // The userdata identity prevents touching a reused HWND after WM_CLOSE.
        unsafe {
            if GetWindowLongPtrW(hwnd, GWLP_USERDATA) == Arc::as_ptr(shared) as isize
                && DestroyWindow(hwnd) == 0
            {
                shared.failed.store(true, Ordering::Release);
            }
        }
        shared.hwnd.store(0, Ordering::Release);
        if shared.failed.load(Ordering::Acquire) {
            Err("owned painting failed".into())
        } else {
            Ok(())
        }
    };
    if unsafe { UnregisterClassW(class.as_ptr(), module) } == 0 {
        Err("owned window class could not be released".into())
    } else {
        outcome
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message == WM_NCCREATE {
        // SAFETY: Win32 supplies CREATESTRUCTW with our retained Arc pointee.
        let create = unsafe { &*(l as *const CREATESTRUCTW) };
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize);
        }
    }
    let pointer = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const Shared;
    if let Some(state) = unsafe { pointer.as_ref() } {
        match message {
            WM_ERASEBKGND => return 1,
            WM_PAINT => {
                paint::paint(hwnd, state);
                return 0;
            }
            WM_CLOSE => {
                // An external close request fails the fixture but cannot destroy
                // or recycle the HWND while its capture consumer still owns it.
                // Only OwnedWindow::close/Drop releases the owner-loop lifetime.
                state.failed.store(true, Ordering::Release);
                return 0;
            }
            WM_DESTROY => {
                unsafe {
                    PostQuitMessage(0);
                }
                return 0;
            }
            WM_NCDESTROY => {
                state.hwnd.store(0, Ordering::Release);
                unsafe {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                }
            }
            _ => {}
        }
    }
    unsafe { DefWindowProcW(hwnd, message, w, l) }
}
