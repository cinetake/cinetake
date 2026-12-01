use std::sync::atomic::Ordering;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, FillRect, GdiFlush, HDC, PAINTSTRUCT,
};

use super::{Role, Shared};
use crate::oracle::{ID_BAR_HEIGHT, QUADRANTS_RGB, SIZE};

pub(super) fn paint(hwnd: HWND, state: &Shared) {
    let mut paint = PAINTSTRUCT::default();
    // SAFETY: called on the owning window thread in response to WM_PAINT.
    let dc = unsafe { BeginPaint(hwnd, &mut paint) };
    if dc.is_null() {
        state.failed.store(true, Ordering::Release);
        return;
    }
    let id = state.requested.load(Ordering::Acquire);
    let mut okay = id < 4;
    if state.role == Role::Cover {
        okay &= rectangle(dc, [0, 0, SIZE[0] as i32, SIZE[1] as i32], [255, 0, 255]);
    } else {
        let half = SIZE[0] as i32 / 2;
        let bar = ID_BAR_HEIGHT as i32;
        let middle = (SIZE[1] as i32 + bar) / 2;
        for (bit, x) in [(0, 0), (1, half)] {
            let value = if id & (1 << bit) == 0 { 0 } else { 255 };
            okay &= rectangle(dc, [x, 0, x + half, bar], [value; 3]);
        }
        for (bounds, color) in [
            [0, bar, half, middle],
            [half, bar, SIZE[0] as i32, middle],
            [0, middle, half, SIZE[1] as i32],
            [half, middle, SIZE[0] as i32, SIZE[1] as i32],
        ]
        .into_iter()
        .zip(QUADRANTS_RGB)
        {
            okay &= rectangle(dc, bounds, color);
        }
    }
    // Acknowledgement follows completion of the owning thread's GDI batch.
    unsafe {
        okay &= EndPaint(hwnd, &paint) != 0;
        okay &= GdiFlush() != 0;
    }
    if okay {
        state.painted.store(id, Ordering::Release);
    } else {
        state.failed.store(true, Ordering::Release);
    }
}

fn rectangle(dc: HDC, [left, top, right, bottom]: [i32; 4], rgb: [u8; 3]) -> bool {
    let color = u32::from(rgb[0]) | (u32::from(rgb[1]) << 8) | (u32::from(rgb[2]) << 16);
    let rectangle = RECT {
        left,
        top,
        right,
        bottom,
    };
    // SAFETY: a temporary brush paints only the owned client DC and is released.
    unsafe {
        let brush = CreateSolidBrush(color);
        if brush.is_null() {
            return false;
        }
        let success = FillRect(dc, &rectangle, brush) != 0;
        let deleted = DeleteObject(brush) != 0;
        success && deleted
    }
}
