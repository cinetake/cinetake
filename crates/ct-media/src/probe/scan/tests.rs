//! Duration scans with small limits. Fixtures come from the FFmpeg command-line tool.

use super::*;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Raw MJPEG: 50 pictures at the demuxer's default 25 fps (2 s), no duration.
fn raw_mjpeg(dir: &Path) -> PathBuf {
    let out = dir.join("camera.mjpeg");
    let output = Command::new(crate::test_ffmpeg::tool("ffmpeg"))
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(["-f", "lavfi", "-i", "testsrc=s=64x48:r=25:d=2"])
        .args(["-c:v", "mjpeg", "-f", "mjpeg"])
        .arg(&out)
        .output()
        .expect("install FFmpeg tools or set FFMPEG_BIN/FFMPEG_DIR");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    out
}

fn run(path: &Path, limits: &Limits, cancel: bool) -> Result<Scan> {
    crate::init();
    let mut input = crate::restricted_input::open(path).unwrap();
    assert!(input.duration() <= 0, "the fixture must lack a duration");
    let primary = input.streams().best(Type::Video).map(|s| s.index());
    scan(
        &mut input,
        primary,
        false,
        true,
        limits,
        &AtomicBool::new(cancel),
    )
}

#[test]
fn a_complete_scan_reports_the_presentation_end() {
    let dir = tempfile::tempdir().unwrap();
    let path = raw_mjpeg(dir.path());
    let scan = run(&path, &LIMITS, false).unwrap();
    assert_eq!(scan.pictures, 50);
    assert_eq!(scan.end, Time::from_seconds(2.0));
    let size = std::fs::metadata(&path).unwrap().len();
    assert!(scan.read > size * 9 / 10, "{} of {size} bytes", scan.read);
}

#[test]
fn a_scan_past_its_limits_leaves_the_end_unknown() {
    let dir = tempfile::tempdir().unwrap();
    let path = raw_mjpeg(dir.path());
    let bytes = Limits {
        bytes: 8 << 10,
        ..LIMITS
    };
    let scan = run(&path, &bytes, false).unwrap();
    assert!(scan.pictures > 1, "still a video");
    assert!(scan.read < 16 << 10, "stops near its budget: {}", scan.read);
    assert_eq!(scan.end, Time::ZERO, "no partial length");
    let packets = Limits {
        packets: 10,
        ..LIMITS
    };
    let scan = run(&path, &packets, false).unwrap();
    assert_eq!((scan.packets, scan.end), (10, Time::ZERO));
}

#[test]
fn a_cancelled_scan_stops() {
    let dir = tempfile::tempdir().unwrap();
    let path = raw_mjpeg(dir.path());
    assert!(matches!(
        run(&path, &LIMITS, true),
        Err(MediaError::Cancelled)
    ));
    assert!(matches!(
        crate::probe::probe_cancellable(&path, &AtomicBool::new(true)),
        Err(MediaError::Cancelled)
    ));
    assert!(crate::probe::probe(&path).unwrap().duration > Time::ZERO);
}
