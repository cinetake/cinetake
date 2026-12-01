//! A capture-excluded, per-pixel-alpha drawing surface owned by the recorder UI.
//! Created, presented and destroyed on the UI thread. No capture source is opened.
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::marker::PhantomData;
use std::ptr::{null, null_mut};
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Instant;

use windows_sys::Win32::Foundation::{
    GetLastError, HWND, LPARAM, LRESULT, POINT, SIZE, SetLastError, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, HBITMAP,
    HDC, HGDIOBJ, ReleaseDC, SelectObject,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetCapture, ReleaseCapture, SetCapture, VK_ESCAPE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Debug, Clone, Copy)]
pub enum PointerKind {
    Down,
    Move,
    Up,
    Cancel,
    Escape,
}
#[derive(Debug, Clone, Copy)]
pub struct PointerEvent {
    pub kind: PointerKind,
    pub position: [f32; 2],
    pub at: Instant,
}
#[derive(Default)]
struct Input {
    queue: RefCell<VecDeque<PointerEvent>>,
    interactive: Cell<bool>,
    escape_down: Cell<bool>,
}
impl Input {
    fn push(&self, kind: PointerKind, position: [f32; 2]) {
        let mut queue = self.queue.borrow_mut();
        // Freehand turns between UI frames must survive. Overflow cancels the
        // gesture rather than connecting across missing points.
        if queue.len() >= 2048 {
            queue.clear();
            queue.push_back(PointerEvent {
                kind: PointerKind::Cancel,
                position,
                at: Instant::now(),
            });
        } else {
            queue.push_back(PointerEvent {
                kind,
                position,
                at: Instant::now(),
            });
        }
    }
}

/// This value is deliberately !Send: Win32 window ownership stays on the UI thread.
pub struct DrawingOverlay {
    hwnd: HWND,
    input: Box<Input>,
    bitmap: Option<Bitmap>,
    _ui_thread: PhantomData<Rc<()>>,
}

impl DrawingOverlay {
    pub fn new(owner: usize) -> Result<Self, String> {
        if !supports_capture_exclusion() {
            return Err("live drawings require Windows 10 version 2004 or later".into());
        }
        // SAFETY: a possibly stale owner is queried before it can be used; the new
        // window's class and state pointer belong to this process and remain alive.
        unsafe {
            let mut process = 0;
            if owner == 0
                || GetWindowThreadProcessId(owner as HWND, &mut process) == 0
                || process != GetCurrentProcessId()
            {
                return Err("recording toolbar window is unavailable".into());
            }
            let name = class_name()?;
            let input = Box::<Input>::default();
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST,
                name.as_ptr(),
                name.as_ptr(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                owner as HWND,
                null_mut(),
                GetModuleHandleW(null()),
                input.as_ref() as *const Input as *const c_void,
            );
            if hwnd.is_null() {
                return Err(last_error("CreateWindowExW"));
            }
            let result = Self {
                hwnd,
                input,
                bitmap: None,
                _ui_thread: PhantomData,
            };
            // Never show even a draft until the OS confirms capture exclusion.
            if !super::exclude_from_capture(hwnd as usize, true) || !result.is_excluded() {
                return Err("Windows could not exclude the drawing overlay from capture".into());
            }
            Ok(result)
        }
    }

    fn is_excluded(&self) -> bool {
        let mut affinity = 0;
        // SAFETY: only queries this object's window.
        unsafe {
            GetWindowDisplayAffinity(self.hwnd, &mut affinity) != 0
                && affinity == WDA_EXCLUDEFROMCAPTURE
        }
    }

    pub fn events(&self) -> Vec<PointerEvent> {
        if self.input.interactive.get() {
            // SAFETY: read-only key state, active only during explicit drawing mode.
            let down = unsafe { GetAsyncKeyState(VK_ESCAPE as i32) } < 0;
            if down && !self.input.escape_down.replace(down) {
                self.input.push(PointerKind::Escape, [0.0; 2]);
            } else {
                self.input.escape_down.set(down);
            }
        }
        self.input.queue.borrow_mut().drain(..).collect()
    }

    /// Premultiplied RGBA. A transparent hole keeps the toolbar clickable even
    /// during drawing. Transparent pixels use native layered-window hit testing.
    pub fn present(
        &mut self,
        origin: [i32; 2],
        size: [u32; 2],
        rgba: &[u8],
        interactive: bool,
        toolbar: Option<([i32; 2], [u32; 2])>,
    ) -> Result<(), String> {
        let len = u64::from(size[0]) * u64::from(size[1]) * 4;
        if size.contains(&0)
            || size.iter().any(|s| *s > 16384)
            || len > 256 * 1024 * 1024
            || rgba.len() as u64 != len
        {
            return Err("invalid drawing surface size".into());
        }
        if !self.is_excluded() {
            self.hide();
            return Err("drawing overlay capture exclusion was lost".into());
        }
        if self.bitmap.as_ref().is_none_or(|b| b.size != size) {
            self.bitmap = Some(Bitmap::new(size)?);
        }
        let bitmap = self.bitmap.as_mut().unwrap();
        // SAFETY: CreateDIBSection allocated exactly size*4 bytes; it is not being
        // used by another thread. The input length was checked above.
        let pixels = unsafe { std::slice::from_raw_parts_mut(bitmap.bits as *mut u8, rgba.len()) };
        for (to, from) in pixels
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(rgba.as_chunks::<4>().0)
        {
            to.copy_from_slice(&[
                from[2],
                from[1],
                from[0],
                from[3].max(u8::from(interactive)),
            ]);
        }
        if let Some((bar_origin, bar_size)) = toolbar {
            let left = (i64::from(bar_origin[0]) - i64::from(origin[0]))
                .clamp(0, i64::from(size[0])) as usize;
            let top = (i64::from(bar_origin[1]) - i64::from(origin[1])).clamp(0, i64::from(size[1]))
                as usize;
            let right = (i64::from(bar_origin[0]) + i64::from(bar_size[0]) - i64::from(origin[0]))
                .clamp(0, i64::from(size[0])) as usize;
            let bottom = (i64::from(bar_origin[1]) + i64::from(bar_size[1]) - i64::from(origin[1]))
                .clamp(0, i64::from(size[1])) as usize;
            for y in top..bottom {
                pixels[(y * size[0] as usize + left) * 4..(y * size[0] as usize + right) * 4]
                    .fill(0);
            }
        }
        // No RefCell borrow crosses a native call, including synchronous messages.
        self.input.interactive.set(interactive);
        let exstyle = WS_EX_LAYERED
            | WS_EX_NOACTIVATE
            | WS_EX_TOOLWINDOW
            | WS_EX_TOPMOST
            | if interactive { 0 } else { WS_EX_TRANSPARENT };
        // SAFETY: all handles belong to this UI-thread surface; source points and
        // bitmap dimensions match the checked allocation.
        unsafe {
            SetLastError(0);
            let previous = SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, exstyle as isize);
            if previous == 0 && GetLastError() != 0 {
                let error = last_error("SetWindowLongPtrW");
                self.hide();
                return Err(error);
            }
            if !interactive && GetCapture() == self.hwnd {
                ReleaseCapture();
            }
            let destination = POINT {
                x: origin[0],
                y: origin[1],
            };
            let dimensions = SIZE {
                cx: size[0] as i32,
                cy: size[1] as i32,
            };
            let source = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            if UpdateLayeredWindow(
                self.hwnd,
                null_mut(),
                &destination,
                &dimensions,
                bitmap.dc,
                &source,
                0,
                &blend,
                ULW_ALPHA,
            ) == 0
            {
                let error = last_error("UpdateLayeredWindow");
                self.hide();
                return Err(error);
            }
            ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
        Ok(())
    }

    pub fn hide(&self) {
        self.input.interactive.set(false);
        // SAFETY: owned window only; never releases another application's capture.
        unsafe {
            if GetCapture() == self.hwnd {
                ReleaseCapture();
            }
            ShowWindow(self.hwnd, SW_HIDE);
        }
        self.input.queue.borrow_mut().clear();
    }
}

impl Drop for DrawingOverlay {
    fn drop(&mut self) {
        self.hide();
        // SAFETY: state and bitmap outlive DestroyWindow and its synchronous messages.
        unsafe {
            DestroyWindow(self.hwnd);
        }
    }
}

struct Bitmap {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut c_void,
    size: [u32; 2],
}
impl Bitmap {
    fn new(size: [u32; 2]) -> Result<Self, String> {
        // SAFETY: temporary screen DC is released on every path; the bitmap is
        // selected only into the newly owned memory DC.
        unsafe {
            let screen = GetDC(null_mut());
            if screen.is_null() {
                return Err(last_error("GetDC"));
            }
            let dc = CreateCompatibleDC(screen);
            let mut bits = null_mut();
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: size[0] as i32,
                    biHeight: -(size[1] as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..Default::default()
                },
                ..Default::default()
            };
            let bitmap = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            ReleaseDC(null_mut(), screen);
            if dc.is_null() || bitmap.is_null() || bits.is_null() {
                if !bitmap.is_null() {
                    DeleteObject(bitmap);
                }
                if !dc.is_null() {
                    DeleteDC(dc);
                }
                return Err(last_error("CreateDIBSection"));
            }
            let previous = SelectObject(dc, bitmap);
            if previous.is_null() || previous as isize == -1 {
                DeleteObject(bitmap);
                DeleteDC(dc);
                return Err(last_error("SelectObject"));
            }
            Ok(Self {
                dc,
                bitmap,
                previous,
                bits,
                size,
            })
        }
    }
}
impl Drop for Bitmap {
    fn drop(&mut self) {
        // SAFETY: reselect the previous bitmap before freeing this owned one.
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
fn class_name() -> Result<&'static Vec<u16>, String> {
    static NAME: OnceLock<Vec<u16>> = OnceLock::new();
    static CLASS: OnceLock<Result<(), String>> = OnceLock::new();
    let name = NAME.get_or_init(|| "CaptureDrawingOverlay.1\0".encode_utf16().collect());
    CLASS
        .get_or_init(|| {
            // SAFETY: class name has static storage and callback uses only owned state.
            unsafe {
                let class = WNDCLASSW {
                    lpfnWndProc: Some(window_proc),
                    hInstance: GetModuleHandleW(null()),
                    hCursor: LoadCursorW(null_mut(), IDC_CROSS),
                    lpszClassName: name.as_ptr(),
                    ..Default::default()
                };
                if RegisterClassW(&class) == 0 {
                    Err(last_error("RegisterClassW"))
                } else {
                    Ok(())
                }
            }
        })
        .clone()?;
    Ok(name)
}
fn last_error(operation: &str) -> String {
    format!("{operation}: {}", std::io::Error::last_os_error())
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: WM_NCCREATE provides CREATESTRUCTW. The Box<Input> remains alive
    // through DestroyWindow; WM_NCDESTROY clears the pointer before it is freed.
    unsafe {
        if message == WM_NCCREATE {
            let create = &*(lparam as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize);
        }
        let pointer = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Input;
        if !pointer.is_null() {
            let input = &*pointer;
            let position = [
                (lparam as u16 as i16) as f32,
                ((lparam >> 16) as u16 as i16) as f32,
            ];
            match message {
                WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
                WM_LBUTTONDOWN if input.interactive.get() => {
                    input.push(PointerKind::Down, position);
                    SetCapture(hwnd);
                    return 0;
                }
                WM_MOUSEMOVE if input.interactive.get() => {
                    input.push(PointerKind::Move, position);
                    return 0;
                }
                WM_LBUTTONUP if input.interactive.get() => {
                    input.push(PointerKind::Up, position);
                    if GetCapture() == hwnd {
                        ReleaseCapture();
                    }
                    return 0;
                }
                WM_RBUTTONDOWN if input.interactive.get() => {
                    input.push(PointerKind::Escape, position);
                    return 0;
                }
                WM_CAPTURECHANGED => input.push(PointerKind::Cancel, position),
                WM_NCDESTROY => {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                }
                _ => {}
            }
        }
        DefWindowProcW(hwnd, message, wparam, lparam)
    }
}

// WDA_EXCLUDEFROMCAPTURE is only implemented from build 19041; older Windows
// accepts the flag as WDA_MONITOR and would put a black rectangle in the video.
// https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-setwindowdisplayaffinity
fn supports_capture_exclusion() -> bool {
    #[repr(C)]
    struct Version {
        size: u32,
        major: u32,
        minor: u32,
        build: u32,
        platform: u32,
        service_pack: [u16; 128],
    }
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn RtlGetVersion(version: *mut Version) -> i32;
    }
    let mut version = Version {
        size: std::mem::size_of::<Version>() as u32,
        major: 0,
        minor: 0,
        build: 0,
        platform: 0,
        service_pack: [0; 128],
    };
    // SAFETY: initialized ABI-compatible OSVERSIONINFOW with its required size.
    unsafe {
        RtlGetVersion(&mut version) >= 0
            && (version.major > 10 || (version.major == 10 && version.build >= 19041))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn freehand_input_retains_every_turn_and_cancels_a_queue_overflow() {
        let input = Input::default();
        input.push(PointerKind::Down, [10.0, 10.0]);
        for position in [[20.0, 10.0], [20.0, 20.0], [10.0, 20.0], [10.0, 10.0]] {
            input.push(PointerKind::Move, position);
        }
        input.push(PointerKind::Up, [10.0, 10.0]);
        let events: Vec<_> = input.queue.borrow_mut().drain(..).collect();
        assert_eq!(
            events.len(),
            6,
            "freehand corners must survive between UI frames"
        );
        assert_eq!(events[2].position, [20.0, 20.0]);
        for i in 0..=2048 {
            input.push(PointerKind::Move, [i as f32, 0.0]);
        }
        let queue = input.queue.borrow();
        assert_eq!(queue.len(), 1);
        assert!(
            matches!(queue[0].kind, PointerKind::Cancel),
            "overflow cannot join across lost geometry"
        );
    }

    #[test]
    #[ignore = "Creates only owned offscreen windows; needs an interactive Windows desktop, no capture or input injection"]
    fn native_drawing_surface_preserves_capture_exclusion_and_mouse_routes() {
        // SAFETY: the test owns both windows, never captures a screen, and sends
        // messages only to its own offscreen overlay. Drop order destroys children first.
        unsafe {
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            let owner = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class.as_ptr(),
                class.as_ptr(),
                WS_POPUP,
                -30000,
                -30000,
                320,
                240,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            assert!(!owner.is_null());
            struct Owner(HWND);
            impl Drop for Owner {
                fn drop(&mut self) {
                    unsafe {
                        DestroyWindow(self.0);
                    }
                }
            }
            let _owner = Owner(owner);
            let mut surface = DrawingOverlay::new(owner as usize).unwrap();
            assert!(surface.is_excluded());
            let rgba = vec![0; 320 * 240 * 4];
            surface
                .present(
                    [-30000, -30000],
                    [320, 240],
                    &rgba,
                    true,
                    Some(([-30000, -30000], [40, 30])),
                )
                .unwrap();
            assert_eq!(
                GetWindowLongPtrW(surface.hwnd, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT,
                0
            );
            let bitmap = surface.bitmap.as_ref().unwrap();
            let pixels = std::slice::from_raw_parts(bitmap.bits.cast::<u8>(), rgba.len());
            assert_eq!(pixels[3], 0, "toolbar hole remains clickable");
            assert_eq!(
                pixels[(50 * 320 + 50) * 4 + 3],
                1,
                "drawing area receives native hits"
            );
            let at = (80 << 16) | 60;
            SendMessageW(surface.hwnd, WM_LBUTTONDOWN, 0, at);
            SendMessageW(surface.hwnd, WM_MOUSEMOVE, 0, at + 5);
            SendMessageW(surface.hwnd, WM_LBUTTONUP, 0, at + 10);
            let events = surface.events();
            assert!(matches!(
                events.first().map(|e| e.kind),
                Some(PointerKind::Down)
            ));
            assert!(
                events
                    .iter()
                    .any(|e| matches!(e.kind, PointerKind::Up) && e.position == [70.0, 80.0])
            );
            assert_ne!(GetCapture(), surface.hwnd);
            surface
                .present([-30000, -30000], [320, 240], &rgba, false, None)
                .unwrap();
            assert_ne!(
                GetWindowLongPtrW(surface.hwnd, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT,
                0
            );
            assert!(surface.is_excluded());
            surface.hide();
            assert_eq!(IsWindowVisible(surface.hwnd), 0);
        }
    }
}
