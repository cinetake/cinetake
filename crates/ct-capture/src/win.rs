//! Windows capture: screen/window frames (Windows.Graphics.Capture, cursor excluded),
//! cursor shape and position polling, and low-level mouse/keyboard hooks.

mod cadence;
use cadence::{capture_settings, rate_request};
pub mod drawing_overlay;
mod hook_installation;
mod hook_startup;
pub use hook_installation::{InputHookError, InputHookKind};
mod monitor_geometry;
mod region_overlay;
pub mod window_target;
pub use region_overlay::RegionOverlayWindow;

use std::ffi::c_void;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::Instant;

use crossbeam_channel::Sender;
use ct_model::cursor::{CursorImage, MouseButton};
use windows_capture::capture::{Context, GraphicsCaptureApiHandler};
use windows_capture::frame::Frame;
use windows_capture::graphics_capture_api::InternalCaptureControl;
use windows_capture::monitor::Monitor;
use windows_capture::settings::{
    ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
    MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
};
use windows_capture::window::Window;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetObjectW, SelectObject,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyNameTextW, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CURSOR_SHOWING, CURSORINFO, CallNextHookEx, DI_NORMAL, DrawIconEx, GA_ROOT, GetAncestor,
    GetCursorInfo, GetIconInfo, GetWindowDisplayAffinity, HCURSOR, ICONINFO, KBDLLHOOKSTRUCT,
    MSLLHOOKSTRUCT, PostThreadMessageW, WDA_EXCLUDEFROMCAPTURE, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_QUIT, WM_RBUTTONDOWN, WM_RBUTTONUP,
    WM_SYSKEYDOWN, WindowFromPoint,
};

// ---------------------------------------------------------------- COM

/// Keeps the process-wide COM multithreaded apartment alive.
///
/// Capture, audio and WinRT objects live in the MTA, and the `windows` crate caches
/// WinRT activation factories in statics. When the last thread that joined the MTA
/// exits (e.g. after a recording), the MTA is torn down and those cached factories
/// dangle, crashing the next recording. Holding an MTA usage count prevents that.
pub fn ensure_mta() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        let mut cookie = std::ptr::null_mut();
        // SAFETY: plain COM call; the cookie is intentionally never released.
        let hr = unsafe { windows_sys::Win32::System::Com::CoIncrementMTAUsage(&mut cookie) };
        if hr < 0 {
            log::warn!("CoIncrementMTAUsage failed: 0x{hr:08X}");
        }
    });
}

// ---------------------------------------------------------------- displays

#[derive(Debug, Clone, PartialEq)]
pub struct MonitorInfo {
    /// Display number: the `n` of the device name `\\.\DISPLAYn`. [`Target::Monitor`]
    /// and the recorder's capture sources take the same number.
    pub index: usize,
    /// Native device identity (for example `\\.\DISPLAY2`), separate from the friendly name.
    pub device: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    /// Top-left corner in virtual-screen pixels.
    pub origin: [i32; 2],
}

impl MonitorInfo {
    pub fn geometry(&self) -> crate::region::Monitor {
        crate::region::Monitor {
            id: self.device.clone(),
            origin: self.origin,
            size: [self.width, self.height],
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct WindowInfo {
    /// Raw window handle.
    pub handle: usize,
    pub title: String,
    pub process: String,
}

/// Physical geometry of the display containing this exact application window.
/// No fallback to the primary display is guessed for an invalid/offscreen handle.
pub fn window_monitor(handle: usize) -> Option<crate::region::Monitor> {
    monitor_geometry::for_window(handle)
}

pub fn monitors() -> Vec<MonitorInfo> {
    ensure_mta();
    let Ok(list) = Monitor::enumerate() else {
        return Vec::new();
    };
    list.into_iter()
        .enumerate()
        .filter_map(|(i, m)| {
            let geometry = monitor_geometry::query(&m).ok()?;
            Some(MonitorInfo {
                index: display_number(Some(&geometry.id), i),
                device: geometry.id,
                name: m
                    .name()
                    .or_else(|_| m.device_string())
                    .unwrap_or_else(|_| format!("Display {}", i + 1)),
                width: geometry.size[0],
                height: geometry.size[1],
                origin: geometry.origin,
            })
        })
        .collect()
}

/// Number of a display: the `n` of its GDI device name `\\.\DISPLAYn`, or its 1-based
/// enumeration position when the name carries no number.
///
/// Device numbers are not positions: they can have gaps or start above 1 (a docked
/// laptop with the lid closed often has only `\\.\DISPLAY2`), and the enumeration order
/// need not follow them. Listing displays and starting a capture both use this rule.
fn display_number(device_name: Option<&str>, position: usize) -> usize {
    device_name
        .and_then(|name| name.strip_prefix(r"\\.\DISPLAY"))
        .and_then(|number| number.parse().ok())
        .unwrap_or(position + 1)
}

/// Enumeration position of the display numbered `number`, given the device names in
/// enumeration order.
fn display_position(device_names: &[Option<String>], number: usize) -> Option<usize> {
    device_names
        .iter()
        .enumerate()
        .position(|(i, name)| display_number(name.as_deref(), i) == number)
}

/// The display numbered `number` (see [`MonitorInfo::index`]).
fn find_monitor(number: usize) -> Result<Monitor, String> {
    let list = Monitor::enumerate().map_err(|e| e.to_string())?;
    let names: Vec<Option<String>> = list.iter().map(|m| m.device_name().ok()).collect();
    display_position(&names, number)
        .and_then(|i| list.get(i).copied())
        .ok_or_else(|| format!("display {number} not found"))
}

pub fn windows() -> Vec<WindowInfo> {
    ensure_mta();
    let Ok(list) = Window::enumerate() else {
        return Vec::new();
    };
    list.into_iter()
        .filter(|w| w.is_valid())
        .filter_map(|w| {
            let title = w.title().ok().filter(|t| !t.trim().is_empty())?;
            Some(WindowInfo {
                handle: w.as_raw_hwnd() as usize,
                title,
                process: w.process_name().unwrap_or_default(),
            })
        })
        .collect()
}

pub fn desktop_bounds() -> ([i32; 2], [u32; 2]) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
        SM_YVIRTUALSCREEN,
    };
    // SAFETY: read-only virtual desktop metrics in the UI thread's DPI context.
    unsafe {
        (
            [
                GetSystemMetrics(SM_XVIRTUALSCREEN),
                GetSystemMetrics(SM_YVIRTUALSCREEN),
            ],
            [
                GetSystemMetrics(SM_CXVIRTUALSCREEN) as u32,
                GetSystemMetrics(SM_CYVIRTUALSCREEN) as u32,
            ],
        )
    }
}

#[derive(Clone, Debug)]
pub struct WindowFrame {
    pub window: WindowInfo,
    pub origin: [i32; 2],
    pub size: [u32; 2],
}

/// EnumWindows order is front to back. WindowFromPoint would hit the picker itself.
pub fn window_frames(owner: usize) -> Vec<WindowFrame> {
    use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromWindow};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetShellWindow, IsIconic};
    // SAFETY: read-only shell handle query.
    let shell = unsafe { GetShellWindow() } as usize;
    windows()
        .into_iter()
        .filter_map(|window| {
            let handle = window.handle;
            if handle == owner || handle == shell {
                return None;
            }
            let mut cloaked = 0u32;
            // SAFETY: read-only HWND queries. DWMWA_CLOAKED writes a DWORD.
            unsafe {
                if IsIconic(handle as HWND) != 0
                    || MonitorFromWindow(handle as HWND, MONITOR_DEFAULTTONULL).is_null()
                    || (DwmGetWindowAttribute(
                        handle as HWND,
                        DWMWA_CLOAKED as u32,
                        (&raw mut cloaked).cast(),
                        std::mem::size_of::<u32>() as u32,
                    ) >= 0
                        && cloaked != 0)
                {
                    return None;
                }
            }
            let (origin, size) = window_rect(handle)?;
            Some(WindowFrame {
                window,
                origin,
                size,
            })
        })
        .collect()
}

/// Top-left corner and size of a window in virtual-screen pixels.
///
/// This is the visible frame, which is what window capture delivers. `GetWindowRect`
/// (only the fallback) also covers the invisible resize borders, which would shift
/// cursor positions logged relative to the captured picture.
pub fn window_rect(handle: usize) -> Option<([i32; 2], [u32; 2])> {
    let [left, top, right, bottom] = match extended_frame_bounds(handle) {
        Some(r) => [r.left, r.top, r.right, r.bottom],
        None => {
            let r = Window::from_raw_hwnd(handle as *mut c_void).rect().ok()?;
            [r.left, r.top, r.right, r.bottom]
        }
    };
    Some((
        [left, top],
        [(right - left).max(1) as u32, (bottom - top).max(1) as u32],
    ))
}

/// The window frame as drawn by DWM (`DWMWA_EXTENDED_FRAME_BOUNDS`), in physical
/// screen pixels.
fn extended_frame_bounds(handle: usize) -> Option<RECT> {
    let mut rect = RECT::default();
    // SAFETY: the attribute is a RECT and its size is passed along; an invalid handle
    // only makes the call fail.
    let result = unsafe {
        DwmGetWindowAttribute(
            handle as HWND,
            DWMWA_EXTENDED_FRAME_BOUNDS as u32,
            &mut rect as *mut RECT as *mut c_void,
            std::mem::size_of::<RECT>() as u32,
        )
    };
    (result >= 0 && rect.right > rect.left && rect.bottom > rect.top).then_some(rect)
}

// ---------------------------------------------------------------- screen frames

/// The most recent captured picture (BGRA, tightly packed).
#[derive(Clone)]
pub struct GrabbedFrame {
    pub bgra: Arc<Vec<u8>>,
    pub width: u32,
    pub height: u32,
}

pub type LatestFrame = Arc<Mutex<Option<GrabbedFrame>>>;

struct Handler {
    latest: LatestFrame,
    crop: Option<[u32; 4]>,
    scratch: Vec<u8>,
}

type HandlerError = Box<dyn std::error::Error + Send + Sync>;

impl GraphicsCaptureApiHandler for Handler {
    type Flags = (LatestFrame, Option<[u32; 4]>);
    type Error = HandlerError;

    fn new(ctx: Context<Self::Flags>) -> Result<Self, Self::Error> {
        Ok(Self {
            latest: ctx.flags.0,
            crop: ctx.flags.1,
            scratch: Vec::new(),
        })
    }

    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame,
        _control: InternalCaptureControl,
    ) -> Result<(), Self::Error> {
        let (fw, fh) = (frame.width(), frame.height());
        let buffer = match self.crop {
            Some(rect) => {
                let [left, top, right, bottom] = crate::region::frame_crop(rect, [fw, fh])?;
                frame.buffer_crop(left, top, right, bottom)?
            }
            None => frame.buffer()?,
        };
        let (width, height) = (buffer.width(), buffer.height());
        let pixels = buffer.as_nopadding_buffer(&mut self.scratch).to_vec();
        if let Ok(mut slot) = self.latest.lock() {
            *slot = Some(GrabbedFrame {
                bgra: Arc::new(pixels),
                width,
                height,
            });
        }
        Ok(())
    }
}

/// What to capture.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// A display by its number ([`MonitorInfo::index`]).
    Monitor(usize),
    /// A selected display whose geometry must still match at native capture startup.
    SelectedMonitor(crate::region::Monitor),
    /// A window by raw handle.
    Window(usize),
}

pub struct ScreenGrabber {
    control: Option<windows_capture::capture::CaptureControl<Handler, HandlerError>>,
    pub latest: LatestFrame,
}

impl ScreenGrabber {
    /// Starts capturing without the mouse cursor and without the yellow border.
    pub fn start(target: &Target, crop: Option<[u32; 4]>) -> Result<Self, String> {
        Self::start_with_output_rate(target, crop, None).map(|(grabber, _)| grabber)
    }

    pub(crate) fn start_with_output_rate(
        target: &Target,
        crop: Option<[u32; 4]>,
        fps: Option<u32>,
    ) -> Result<(Self, crate::ScreenCadence), String> {
        ensure_mta();
        let (interval, status) = rate_request(fps, || {
            windows_capture::graphics_capture_api::GraphicsCaptureApi::is_minimum_update_interval_supported()
                .inspect_err(|error| log::warn!("checking screen capture interval support: {error}"))
                .ok()
        });
        let latest: LatestFrame = Arc::new(Mutex::new(None));
        let flags = (latest.clone(), crop);
        let control = match target {
            Target::Monitor(number) => {
                let monitor = find_monitor(*number)?;
                Handler::start_free_threaded(capture_settings(monitor, flags, interval))
                    .map_err(|e| e.to_string())?
            }
            Target::SelectedMonitor(expected) => {
                let monitor = selected_monitor(expected)?;
                Handler::start_free_threaded(capture_settings(monitor, flags, interval))
                    .map_err(|e| e.to_string())?
            }
            Target::Window(handle) => {
                let window = Window::from_raw_hwnd(*handle as *mut c_void);
                Handler::start_free_threaded(capture_settings(window, flags, interval))
                    .map_err(|e| e.to_string())?
            }
        };
        Ok((
            Self {
                control: Some(control),
                latest,
            },
            status,
        ))
    }

    /// A source that closed or rejected its frame must not leave the recorder
    /// encoding its last successful picture indefinitely.
    pub fn has_ended(&self) -> bool {
        self.control
            .as_ref()
            .is_some_and(|control| control.is_finished())
    }

    pub(crate) fn finish(&mut self) -> Result<(), String> {
        let Some(control) = self.control.take() else {
            return Ok(());
        };
        // A completed thread needs only joining; do not send it another native
        // message. Preserve its error for the recorder's partial-file result.
        let result = if control.is_finished() {
            control.wait()
        } else {
            control.stop()
        };
        result.map_err(|error| error.to_string())
    }

    pub fn stop(&mut self) {
        if let Err(error) = self.finish() {
            log::warn!("stopping screen capture: {error}");
        }
    }
}

fn selected_monitor(expected: &crate::region::Monitor) -> Result<Monitor, String> {
    let list = Monitor::enumerate().map_err(|error| error.to_string())?;
    let mut matching = list
        .into_iter()
        .filter_map(|monitor| {
            monitor_geometry::query(&monitor)
                .ok()
                .map(|geometry| (monitor, geometry))
        })
        .filter(|(_, geometry)| geometry.id == expected.id);
    let (monitor, current) = matching
        .next()
        .ok_or_else(|| crate::region::RegionError::MissingMonitor.to_string())?;
    if matching.next().is_some() {
        return Err(crate::region::RegionError::MissingMonitor.to_string());
    }
    if &current != expected {
        return Err(crate::region::RegionError::ChangedMonitor.to_string());
    }
    Ok(monitor)
}

impl Drop for ScreenGrabber {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(any(test, feature = "test-support"))]
impl ScreenGrabber {
    /// A grabber that captures nothing, for tests of the recording session.
    pub(crate) fn idle() -> Self {
        Self {
            control: None,
            latest: LatestFrame::default(),
        }
    }

    /// A completed capture worker without opening any device or reading pixels.
    #[cfg(test)]
    pub(crate) fn ended(error: Option<&'static str>) -> Self {
        use windows_capture::capture::{CaptureControl, GraphicsCaptureApiError};
        let latest = LatestFrame::default();
        let handler = Handler {
            latest: latest.clone(),
            crop: None,
            scratch: Vec::new(),
        };
        let thread = std::thread::spawn(move || match error {
            Some(error) => Err(GraphicsCaptureApiError::FrameHandlerError(Box::new(
                std::io::Error::other(error),
            )
                as HandlerError)),
            None => Ok(()),
        });
        let deadline = Instant::now() + std::time::Duration::from_secs(5);
        while !thread.is_finished() {
            assert!(
                Instant::now() < deadline,
                "stand-in capture thread did not end"
            );
            std::thread::yield_now();
        }
        Self {
            latest,
            control: Some(CaptureControl::new(
                thread,
                Arc::new(AtomicBool::new(false)),
                Arc::new(handler.into()),
            )),
        }
    }
}

// ---------------------------------------------------------------- cursor

/// Current cursor: screen position, shape handle, visibility.
pub fn cursor_state() -> Option<([i32; 2], usize, bool)> {
    // SAFETY: CURSORINFO is plain data with its size set.
    unsafe {
        let mut info: CURSORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<CURSORINFO>() as u32;
        if GetCursorInfo(&mut info) == 0 {
            return None;
        }
        Some((
            [info.ptScreenPos.x, info.ptScreenPos.y],
            info.hCursor as usize,
            info.flags & CURSOR_SHOWING != 0,
        ))
    }
}

/// Read a shared application icon for a source tile. A stale HWND or a class
/// without an icon just leaves the picker to use its generic window symbol.
pub fn window_icon(handle: usize) -> Option<CursorImage> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GCLP_HICON, GCLP_HICONSM, GetClassLongPtrW};
    [GCLP_HICONSM, GCLP_HICON].into_iter().find_map(|index| {
        // SAFETY: class icons are borrowed. GetIconInfo accepts both icons and cursors.
        let icon = unsafe { GetClassLongPtrW(handle as HWND, index) };
        (icon != 0).then(|| cursor_image(icon)).flatten()
    })
}

/// Renders a cursor shape to straight-alpha RGBA. Alpha is reconstructed by drawing
/// the cursor on black and on white; inverting (XOR) pixels become opaque black.
pub fn cursor_image(handle: usize) -> Option<CursorImage> {
    let cursor = handle as HCURSOR;
    // SAFETY: GDI calls on objects created and released here; `cursor` is a live handle
    // returned by GetCursorInfo or a borrowed class icon. Neither is destroyed.
    unsafe {
        let mut icon: ICONINFO = std::mem::zeroed();
        if GetIconInfo(cursor, &mut icon) == 0 {
            return None;
        }
        let source = if !icon.hbmColor.is_null() {
            icon.hbmColor
        } else {
            icon.hbmMask
        };
        let mut bm: BITMAP = std::mem::zeroed();
        GetObjectW(
            source as _,
            std::mem::size_of::<BITMAP>() as i32,
            &mut bm as *mut _ as *mut c_void,
        );
        let width = bm.bmWidth.max(1);
        let height = if icon.hbmColor.is_null() {
            bm.bmHeight / 2
        } else {
            bm.bmHeight
        }
        .max(1);
        let hotspot = [icon.xHotspot as i32, icon.yHotspot as i32];
        if !icon.hbmColor.is_null() {
            DeleteObject(icon.hbmColor as _);
        }
        if !icon.hbmMask.is_null() {
            DeleteObject(icon.hbmMask as _);
        }
        let on_black = render_cursor(cursor, width, height, 0x0000_0000)?;
        let on_white = render_cursor(cursor, width, height, 0x00FF_FFFF)?;
        let mut rgba = Vec::with_capacity(on_black.len());
        let (black_px, _) = on_black.as_chunks::<4>();
        let (white_px, _) = on_white.as_chunks::<4>();
        for (b, w) in black_px.iter().zip(white_px) {
            // BGRA byte order from GDI.
            let inverted = w[1] < b[1];
            if inverted {
                rgba.extend_from_slice(&[0, 0, 0, 255]);
                continue;
            }
            let alpha = 255 - (w[1] as i32 - b[1] as i32).clamp(0, 255);
            if alpha == 0 {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
            } else {
                let un = |c: u8| ((c as i32 * 255) / alpha).min(255) as u8;
                rgba.extend_from_slice(&[un(b[2]), un(b[1]), un(b[0]), alpha as u8]);
            }
        }
        Some(CursorImage {
            width: width as u32,
            height: height as u32,
            hotspot,
            rgba,
        })
    }
}

unsafe fn render_cursor(
    cursor: HCURSOR,
    width: i32,
    height: i32,
    background: u32,
) -> Option<Vec<u8>> {
    // SAFETY: see `cursor_image`; all objects are released before returning.
    unsafe {
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        if dc.is_null() {
            return None;
        }
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(
            dc,
            &info,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        );
        if bitmap.is_null() || bits.is_null() {
            DeleteDC(dc);
            return None;
        }
        let old = SelectObject(dc, bitmap as _);
        let count = (width * height) as usize;
        let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, count);
        pixels.fill(background);
        DrawIconEx(
            dc,
            0,
            0,
            cursor,
            width,
            height,
            0,
            std::ptr::null_mut(),
            DI_NORMAL,
        );
        let bytes = std::slice::from_raw_parts(bits as *const u8, count * 4).to_vec();
        SelectObject(dc, old);
        DeleteObject(bitmap as _);
        DeleteDC(dc);
        Some(bytes)
    }
}

// ---------------------------------------------------------------- input hooks

#[derive(Debug, Clone)]
pub enum InputEvent {
    Button {
        at: Instant,
        pos: [i32; 2],
        button: MouseButton,
        down: bool,
        /// The pointer is over a window excluded from screen capture (such as the
        /// recording bar), so the recording does not show what was clicked.
        hidden: bool,
    },
    Key {
        at: Instant,
        keys: String,
    },
}

/// Where hook callbacks send events, and whether keys are recorded.
type HookSink = Mutex<Option<(Sender<InputEvent>, bool)>>;

static HOOK_SINK: OnceLock<HookSink> = OnceLock::new();

fn sink() -> &'static HookSink {
    HOOK_SINK.get_or_init(|| Mutex::new(None))
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let message = wparam as u32;
        let button = match message {
            WM_LBUTTONDOWN | WM_LBUTTONUP => Some((MouseButton::Left, message == WM_LBUTTONDOWN)),
            WM_RBUTTONDOWN | WM_RBUTTONUP => Some((MouseButton::Right, message == WM_RBUTTONDOWN)),
            WM_MBUTTONDOWN | WM_MBUTTONUP => Some((MouseButton::Middle, message == WM_MBUTTONDOWN)),
            _ => None,
        };
        if let Some((button, down)) = button {
            // SAFETY: for WH_MOUSE_LL, lparam points to an MSLLHOOKSTRUCT.
            let info = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
            let at = Instant::now();
            let hidden = excluded_from_capture_at(info.pt);
            if let Ok(guard) = sink().lock()
                && let Some((tx, _)) = guard.as_ref()
            {
                let _ = tx.send(InputEvent::Button {
                    at,
                    pos: [info.pt.x, info.pt.y],
                    button,
                    down,
                    hidden,
                });
            }
        }
    }
    // SAFETY: passing the hook chain on is required.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

/// Whether the top-level window under a screen point is excluded from screen capture.
fn excluded_from_capture_at(point: POINT) -> bool {
    // SAFETY: plain Win32 queries; a window that disappears meanwhile only makes them fail.
    unsafe {
        let window = WindowFromPoint(point);
        if window.is_null() {
            return false;
        }
        let top = GetAncestor(window, GA_ROOT);
        let top = if top.is_null() { window } else { top };
        // A live drawing surface in mouse mode passes clicks to the captured app.
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GWL_EXSTYLE, GetWindowLongPtrW, WS_EX_TRANSPARENT,
        };
        if GetWindowLongPtrW(top, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT != 0 {
            return false;
        }
        let mut affinity = 0;
        GetWindowDisplayAffinity(top, &mut affinity) != 0 && affinity == WDA_EXCLUDEFROMCAPTURE
    }
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && (wparam as u32 == WM_KEYDOWN || wparam as u32 == WM_SYSKEYDOWN) {
        // SAFETY: for WH_KEYBOARD_LL, lparam points to a KBDLLHOOKSTRUCT.
        let info = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        if let Some(keys) = describe_key(info.vkCode, info.scanCode, info.flags)
            && let Ok(guard) = sink().lock()
            && let Some((tx, true)) = guard.as_ref()
        {
            let _ = tx.send(InputEvent::Key {
                at: Instant::now(),
                keys,
            });
        }
    }
    // SAFETY: passing the hook chain on is required.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

/// "Ctrl+Shift+S"-style name of a key press, `None` for bare modifier keys.
fn describe_key(vk: u32, scan: u32, flags: u32) -> Option<String> {
    const MODIFIERS: [u32; 8] = [0x10, 0x11, 0x12, 0x5B, 0x5C, 0xA0, 0xA2, 0xA4];
    if MODIFIERS.contains(&vk) || (0xA0..=0xA5).contains(&vk) {
        return None;
    }
    // SAFETY: plain Win32 queries.
    let down = |key: u16| unsafe { GetAsyncKeyState(key as i32) } as u16 & 0x8000 != 0;
    let mut parts = Vec::new();
    if down(VK_CONTROL) {
        parts.push("Ctrl".to_owned());
    }
    if down(VK_SHIFT) {
        parts.push("Shift".to_owned());
    }
    if down(VK_MENU) {
        parts.push("Alt".to_owned());
    }
    if down(VK_LWIN) || down(VK_RWIN) {
        parts.push("Win".to_owned());
    }
    let mut name = [0u16; 64];
    let extended = if flags & 1 != 0 { 1 << 24 } else { 0 };
    // SAFETY: the buffer length is passed along.
    let len = unsafe {
        GetKeyNameTextW(
            ((scan << 16) | extended) as i32,
            name.as_mut_ptr(),
            name.len() as i32,
        )
    };
    let key = if len > 0 {
        String::from_utf16_lossy(&name[..len as usize])
    } else {
        format!("0x{vk:02X}")
    };
    parts.push(key);
    Some(parts.join("+"))
}

/// Low-level hooks on a dedicated thread with its own message loop.
pub struct InputHooks {
    thread: Option<JoinHandle<()>>,
    thread_id: u32,
}

impl InputHooks {
    /// Starts mouse hooks (and keyboard hooks when `keys` is true).
    pub fn start(tx: Sender<InputEvent>, keys: bool) -> Result<Self, InputHookError> {
        let (id_tx, id_rx) = std::sync::mpsc::channel();
        let ready = Arc::new(AtomicBool::new(false));
        let thread = std::thread::Builder::new()
            .name("input-hooks".into())
            .spawn(hook_startup::prepare(sink(), tx, keys, move || {
                hook_installation::run(keys, id_tx);
            }))
            .expect("spawning the input hook thread");
        ready.store(true, Ordering::Relaxed);
        let (thread, thread_id) = hook_installation::accept(thread, id_rx)?;
        Ok(Self {
            thread: Some(thread),
            thread_id,
        })
    }
}

impl Drop for InputHooks {
    fn drop(&mut self) {
        // SAFETY: posting WM_QUIT ends the hook thread's message loop.
        unsafe {
            PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0);
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        if let Ok(mut guard) = sink().lock() {
            *guard = None;
        }
    }
}

/// Hides a window from all screen captures (Windows 10 2004+), so the recorder's own
/// controls never appear in recordings. Clicks on such windows are not logged either.
pub fn exclude_from_capture(hwnd: usize, exclude: bool) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowDisplayAffinity, WDA_NONE};
    let affinity = if exclude {
        WDA_EXCLUDEFROMCAPTURE
    } else {
        WDA_NONE
    };
    // SAFETY: plain Win32 call on a window handle owned by this process.
    unsafe { SetWindowDisplayAffinity(hwnd as _, affinity) != 0 }
}

// ---------------------------------------------------------------- files

/// Moves files to the recycle bin, without asking and without progress or error
/// windows. Files on drives without a recycle bin are deleted for good. Returns
/// `false` when the files could not be removed.
pub fn move_to_recycle_bin(paths: &[&Path]) -> bool {
    use std::os::windows::ffi::OsStrExt;

    // windows-sys is built without its Shell feature; this is the one function needed.
    // `SHFILEOPSTRUCTW`, which is packed on 32-bit x86 only.
    #[repr(C)]
    #[cfg_attr(target_arch = "x86", repr(packed(1)))]
    struct FileOperation {
        hwnd: HWND,
        func: u32,
        from: *const u16,
        to: *const u16,
        flags: u16,
        any_aborted: i32,
        name_mappings: *mut c_void,
        progress_title: *const u16,
    }
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHFileOperationW(operation: *mut FileOperation) -> i32;
    }
    const FO_DELETE: u32 = 3;
    const FOF_SILENT: u16 = 0x0004;
    const FOF_NOCONFIRMATION: u16 = 0x0010;
    const FOF_ALLOWUNDO: u16 = 0x0040;
    const FOF_NOERRORUI: u16 = 0x0400;

    if paths.is_empty() {
        return true;
    }
    // Full paths, each ending with a null character, and one more null at the end.
    let mut from = Vec::new();
    for path in paths {
        let Ok(path) = std::path::absolute(path) else {
            return false;
        };
        from.extend(path.as_os_str().encode_wide());
        from.push(0);
    }
    from.push(0);
    let mut operation = FileOperation {
        hwnd: std::ptr::null_mut(),
        func: FO_DELETE,
        from: from.as_ptr(),
        to: std::ptr::null(),
        flags: FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI,
        any_aborted: 0,
        name_mappings: std::ptr::null_mut(),
        progress_title: std::ptr::null(),
    };
    // SAFETY: the structure has the layout of SHFILEOPSTRUCTW, and the path list
    // outlives the call.
    let result = unsafe { SHFileOperationW(&mut operation) };
    let aborted = operation.any_aborted;
    result == 0 && aborted == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<Option<String>> {
        list.iter().map(|n| Some((*n).to_owned())).collect()
    }

    #[test]
    fn displays_are_found_by_number_not_by_position() {
        // A docked laptop with the lid closed: the only display is DISPLAY2.
        let docked = names(&[r"\\.\DISPLAY2"]);
        assert_eq!(display_number(docked[0].as_deref(), 0), 2);
        assert_eq!(display_position(&docked, 2), Some(0));
        assert_eq!(display_position(&docked, 1), None);
        // Enumerated in another order than numbered.
        let swapped = names(&[r"\\.\DISPLAY2", r"\\.\DISPLAY1"]);
        assert_eq!(display_position(&swapped, 1), Some(1));
        assert_eq!(display_position(&swapped, 2), Some(0));
        // Without a number in the device name the position counts.
        let unnamed = vec![None, Some("WINDISC".to_owned())];
        assert_eq!(display_number(None, 0), 1);
        assert_eq!(display_position(&unnamed, 2), Some(1));
    }

    #[test]
    fn every_listed_display_resolves_to_itself() {
        for m in monitors() {
            let found = find_monitor(m.index).expect("listed display");
            assert_eq!(
                monitor_geometry::query(&found).unwrap().origin,
                m.origin,
                "{m:?}"
            );
        }
    }

    #[test]
    #[ignore = "captures windows on the desktop"]
    fn window_rect_matches_the_captured_picture() {
        let mut checked = 0;
        for w in windows() {
            let Some((_, size)) = window_rect(w.handle) else {
                continue;
            };
            let Ok(grabber) = ScreenGrabber::start(&Target::Window(w.handle), None) else {
                continue;
            };
            let start = Instant::now();
            let frame = loop {
                let frame = grabber.latest.lock().ok().and_then(|f| f.clone());
                if frame.is_some() || start.elapsed() > std::time::Duration::from_secs(1) {
                    break frame;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            };
            // Minimized windows deliver no picture.
            let Some(frame) = frame else { continue };
            assert_eq!([frame.width, frame.height], size, "{}", w.title);
            checked += 1;
            if checked == 5 {
                break;
            }
        }
        assert!(checked > 0, "no window could be captured");
    }

    #[test]
    #[ignore = "puts a file into the recycle bin"]
    fn discarded_files_go_to_the_recycle_bin() {
        let name = format!("ct-capture-recycle-test-{}.txt", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, b"discarded").unwrap();
        assert!(move_to_recycle_bin(&[&path]));
        assert!(!path.exists());
        assert!(move_to_recycle_bin(&[]), "nothing to do");
    }
}
