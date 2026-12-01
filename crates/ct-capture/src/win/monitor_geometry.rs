//! A testable boundary around the native monitor geometry query.

use windows_capture::monitor::Monitor;
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITORINFOEXW, MonitorFromWindow,
};

pub(super) fn query(monitor: &Monitor) -> Result<crate::region::Monitor, String> {
    snapshot(|info| {
        // SAFETY: the extended structure starts with MONITORINFO and advertises
        // its complete allocation size; the enumerated handle is only queried.
        unsafe { GetMonitorInfoW(monitor.as_raw_hmonitor() as _, &mut info.monitorInfo) != 0 }
    })
}

/// A read-only HWND lookup followed by the same checked geometry snapshot used
/// for capture targets. Invalid or offscreen handles never select another display.
pub(super) fn for_window(handle: usize) -> Option<crate::region::Monitor> {
    for_window_using(
        handle,
        |handle| {
            // SAFETY: the exact supplied HWND is only queried. Invalid handles
            // return null with DEFAULTTONULL; no native window is changed.
            unsafe { MonitorFromWindow(handle as _, MONITOR_DEFAULTTONULL) as usize }
        },
        |monitor| query(&Monitor::from_raw_hmonitor(monitor as _)).ok(),
    )
}

fn for_window_using(
    handle: usize,
    find: impl FnOnce(usize) -> usize,
    geometry: impl FnOnce(usize) -> Option<crate::region::Monitor>,
) -> Option<crate::region::Monitor> {
    if handle == 0 {
        return None;
    }
    let monitor = find(handle);
    (monitor != 0).then(|| geometry(monitor)).flatten()
}

fn snapshot(
    query: impl FnOnce(&mut MONITORINFOEXW) -> bool,
) -> Result<crate::region::Monitor, String> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if !query(&mut info) {
        return Err("cannot query display geometry".into());
    }
    let rect = info.monitorInfo.rcMonitor;
    let width = rect
        .right
        .checked_sub(rect.left)
        .filter(|value| *value > 0)
        .ok_or_else(|| "invalid display width".to_owned())?;
    let height = rect
        .bottom
        .checked_sub(rect.top)
        .filter(|value| *value > 0)
        .ok_or_else(|| "invalid display height".to_owned())?;
    let end = info
        .szDevice
        .iter()
        .position(|unit| *unit == 0)
        .filter(|end| *end > 0)
        .ok_or_else(|| "invalid display device identity".to_owned())?;
    let id = String::from_utf16(&info.szDevice[..end]).map_err(|error| error.to_string())?;
    // Device identity, origin and resolution belong to this one native snapshot.
    // Separate display-mode queries could observe a topology change in between.
    Ok(crate::region::Monitor {
        id,
        origin: [rect.left, rect.top],
        size: [width as u32, height as u32],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Foundation::RECT;

    #[test]
    fn window_monitor_forwards_exact_handle_and_its_single_geometry_snapshot() {
        let expected = crate::region::Monitor {
            id: "generated-display".into(),
            origin: [-2560, -200],
            size: [2560, 1440],
        };
        let result = for_window_using(
            123,
            |handle| {
                assert_eq!(handle, 123);
                456
            },
            |monitor| {
                assert_eq!(monitor, 456);
                Some(expected.clone())
            },
        );
        assert_eq!(result, Some(expected));
    }

    #[test]
    fn window_monitor_missing_handle_or_monitor_cannot_query_guessed_geometry() {
        assert!(
            for_window_using(0, |_| panic!("no HWND to query"), |_| panic!("no monitor")).is_none()
        );
        assert!(for_window_using(123, |_| 0, |_| panic!("null monitor")).is_none());
    }

    #[test]
    fn window_monitor_preserves_geometry_query_failure() {
        assert!(for_window_using(123, |_| 456, |_| None).is_none());
    }

    #[test]
    fn monitor_snapshot_failed_query_is_not_a_valid_display_at_zero() {
        assert!(
            snapshot(|_| false).is_err(),
            "a failed native query must not invent origin zero with stale dimensions"
        );
    }

    #[test]
    fn monitor_snapshot_identity_origin_and_size_come_from_one_query() {
        let mut calls = 0;
        let geometry = snapshot(|info| {
            calls += 1;
            assert_eq!(
                info.monitorInfo.cbSize as usize,
                std::mem::size_of::<MONITORINFOEXW>()
            );
            info.monitorInfo.rcMonitor = RECT {
                left: -2560,
                top: -200,
                right: 0,
                bottom: 1240,
            };
            let name: Vec<_> = r"\\.\DISPLAY2".encode_utf16().collect();
            info.szDevice[..name.len()].copy_from_slice(&name);
            true
        })
        .unwrap();
        assert_eq!(calls, 1);
        assert_eq!(
            geometry,
            crate::region::Monitor {
                id: r"\\.\DISPLAY2".into(),
                origin: [-2560, -200],
                size: [2560, 1440]
            },
            "a topology change cannot combine an old device or resolution with a new origin"
        );
    }

    #[test]
    fn monitor_snapshot_rejects_empty_reversed_overflow_and_invalid_identity() {
        for rect in [
            RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 1080,
            },
            RECT {
                left: 0,
                top: 100,
                right: 1920,
                bottom: 0,
            },
            RECT {
                left: i32::MIN,
                top: 0,
                right: i32::MAX,
                bottom: 1080,
            },
        ] {
            assert!(
                snapshot(|info| {
                    info.monitorInfo.rcMonitor = rect;
                    info.szDevice[0] = 65;
                    true
                })
                .is_err()
            );
        }
        for name in [vec![], vec![0xd800], vec![65; 32]] {
            assert!(
                snapshot(|info| {
                    info.monitorInfo.rcMonitor = RECT {
                        left: -1920,
                        top: 0,
                        right: 0,
                        bottom: 1080,
                    };
                    info.szDevice[..name.len()].copy_from_slice(&name);
                    true
                })
                .is_err()
            );
        }
    }
}
