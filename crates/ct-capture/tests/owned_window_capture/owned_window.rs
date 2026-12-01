//! Owns one opaque, nonactivating test window; never selects another HWND.

#[path = "owned_cover.rs"]
mod cover;
pub use cover::OwnedCover;

#[path = "window_native.rs"]
mod native;
#[path = "window_paint.rs"]
mod paint;

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GA_ROOT, GW_CHILD, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetAncestor, GetClassNameW, GetClientRect,
    GetWindow, GetWindowLongPtrW, GetWindowThreadProcessId, WS_CHILD, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Target,
    Cover,
}

struct Shared {
    role: Role,
    requested: AtomicU8,
    painted: AtomicU8,
    failed: AtomicBool,
    closing: AtomicBool,
    hwnd: AtomicUsize,
}

pub struct OwnedWindow {
    shared: Arc<Shared>,
    class: Vec<u16>,
    thread: Option<JoinHandle<Result<(), String>>>,
}

impl OwnedWindow {
    pub fn open() -> Result<Self, String> {
        Self::open_role(Role::Target)
    }

    fn open_role(role: Role) -> Result<Self, String> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let class: Vec<u16> = format!(
            "ct-owned-window-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        )
        .encode_utf16()
        .chain(Some(0))
        .collect();
        let shared = Arc::new(Shared {
            role,
            requested: AtomicU8::new(0),
            painted: AtomicU8::new(u8::MAX),
            failed: AtomicBool::new(false),
            closing: AtomicBool::new(false),
            hwnd: AtomicUsize::new(0),
        });
        let (tx, rx) = mpsc::channel();
        let thread = {
            let (shared, class) = (shared.clone(), class.clone());
            std::thread::spawn(move || native::run(shared, class, tx))
        };
        let window = Self {
            shared,
            class,
            thread: Some(thread),
        };
        rx.recv_timeout(Duration::from_secs(3))
            .map_err(|_| "owned window did not become ready".to_owned())??;
        window.validate()?;
        window.wait_painted(0)?;
        Ok(window)
    }

    pub fn handle(&self) -> usize {
        self.shared.hwnd.load(Ordering::Acquire)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.shared.failed.load(Ordering::Acquire) {
            return Err("owned window received an unexpected close or paint failure".into());
        }
        let hwnd = self.handle() as HWND;
        let mut process = 0;
        let mut class = [0u16; 128];
        let mut client = windows_sys::Win32::Foundation::RECT::default();
        // SAFETY: queries only; the dedicated thread retains this HWND until close.
        let valid = unsafe {
            let class_len = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32);
            GetWindowThreadProcessId(hwnd, &mut process) != 0
                && process == GetCurrentProcessId()
                && GetAncestor(hwnd, GA_ROOT) == hwnd
                && GetWindow(hwnd, GW_CHILD).is_null()
                && GetWindow(hwnd, GW_OWNER).is_null()
                && GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & WS_CHILD == 0
                && GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & (WS_EX_LAYERED | WS_EX_TRANSPARENT)
                    == 0
                && GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32
                    & (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW)
                    == (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW)
                && (GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0)
                    == (self.shared.role == Role::Cover)
                && class_len > 0
                && class[..class_len as usize] == self.class[..self.class.len() - 1]
                && GetClientRect(hwnd, &mut client) != 0
        };
        if !valid || [client.right, client.bottom] != crate::oracle::SIZE.map(|v| v as i32) {
            return Err("owned HWND identity, opacity, root, or client size changed".into());
        }
        Ok(())
    }

    pub fn show(&self, id: u8) -> Result<(), String> {
        if id >= 4 {
            return Err("pattern ID is outside the fixture".into());
        }
        self.validate()?;
        // Only shared data crosses threads. The owner paints its own HWND; no
        // posted raw handle can accidentally address a subsequently reused HWND.
        self.shared.requested.store(id, Ordering::Release);
        self.wait_painted(id)
    }

    fn wait_painted(&self, id: u8) -> Result<(), String> {
        let start = Instant::now();
        while self.shared.painted.load(Ordering::Acquire) != id {
            if self.shared.failed.load(Ordering::Acquire)
                || self.thread.as_ref().is_none_or(JoinHandle::is_finished)
                || start.elapsed() >= Duration::from_secs(2)
            {
                return Err("owned window paint failed or timed out".into());
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        if self.shared.failed.load(Ordering::Acquire) {
            return Err("owned window painting failed".into());
        }
        native::flush_presentation()
    }

    fn shutdown(&mut self) -> Result<(), String> {
        self.shared.closing.store(true, Ordering::Release);
        self.thread.take().map_or(Ok(()), |thread| {
            thread
                .join()
                .map_err(|_| "owned window thread panicked".to_owned())?
        })
    }

    pub fn close(mut self) -> Result<(), String> {
        self.shutdown()
    }
}

impl Drop for OwnedWindow {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}
