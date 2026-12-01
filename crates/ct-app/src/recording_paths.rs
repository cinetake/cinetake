//! File-name timestamps shared by recording and portable voice narration.
//!
//! Windows retains its existing local-time filenames. Other targets use an explicit
//! Unix timestamp; filename disambiguation remains with each recording operation.

#[cfg(windows)]
pub(crate) fn filename_stamp() -> String {
    // SAFETY: GetLocalTime fills a plain struct owned by this stack frame.
    let time = unsafe {
        let mut time = std::mem::zeroed::<windows_sys::Win32::Foundation::SYSTEMTIME>();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut time);
        time
    };
    format_local_stamp(
        time.wYear,
        time.wMonth,
        time.wDay,
        time.wHour,
        time.wMinute,
        time.wSecond,
    )
}

/// UTC observation when an explicitly armed guided capture is submitted to its
/// owned native worker. It is not a first-frame timestamp or a media clock.
#[cfg(windows)]
pub(crate) fn utc_recording_stamp() -> String {
    let mut now = windows_sys::Win32::Foundation::SYSTEMTIME::default();
    // SAFETY: valid initialized SDK output structure owned by this stack frame.
    unsafe {
        windows_sys::Win32::System::SystemInformation::GetSystemTime(&mut now);
    }
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond, now.wMilliseconds
    )
}

#[cfg(not(windows))]
pub(crate) fn filename_stamp() -> String {
    unix_stamp(std::time::SystemTime::now())
}

#[cfg(any(windows, test))]
fn format_local_stamp(
    year: u16,
    month: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
) -> String {
    format!("{year:04}-{month:02}-{day:02} {hour:02}-{minute:02}-{second:02}")
}

#[cfg(any(not(windows), test))]
fn unix_stamp(at: std::time::SystemTime) -> String {
    match at.duration_since(std::time::UNIX_EPOCH) {
        Ok(elapsed) => format!("unix-{}-{:09}", elapsed.as_secs(), elapsed.subsec_nanos()),
        Err(error) => {
            let before = error.duration();
            format!(
                "before-unix-{}-{:09}",
                before.as_secs(),
                before.subsec_nanos()
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, UNIX_EPOCH};

    #[test]
    fn windows_filename_format_stays_unchanged() {
        assert_eq!(
            format_local_stamp(2026, 10, 30, 21, 7, 9),
            "2026-10-30 21-07-09"
        );
    }

    #[test]
    fn portable_filename_stamp_has_no_path_or_time_zone_dependency() {
        for (at, expected) in [
            (UNIX_EPOCH, "unix-0-000000000"),
            (
                UNIX_EPOCH + Duration::new(42, 123_456_700),
                "unix-42-123456700",
            ),
            (
                UNIX_EPOCH - Duration::new(42, 123_456_700),
                "before-unix-42-123456700",
            ),
        ] {
            let actual = unix_stamp(at);
            assert_eq!(actual, expected);
            assert!(
                actual
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            );
        }
    }
}
