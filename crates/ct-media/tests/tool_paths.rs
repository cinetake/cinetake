//! FFmpeg fixture-tool discovery must not require a Windows SDK at compile time.

#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;

use std::path::Path;

#[test]
fn explicit_bin_directory_wins_over_sdk() {
    assert_eq!(
        ffmpeg_tools::resolve(
            "ffmpeg",
            true,
            Some(Path::new("custom tools")),
            Some(Path::new("sdk"))
        ),
        Path::new("custom tools/ffmpeg.exe")
    );
}

#[test]
fn sdk_tools_use_the_targets_executable_suffix() {
    for (windows, suffix) in [(true, ".exe"), (false, "")] {
        for program in ["ffmpeg", "ffprobe"] {
            assert_eq!(
                ffmpeg_tools::resolve(program, windows, None, Some(Path::new("sdk"))),
                Path::new("sdk/bin").join(format!("{program}{suffix}"))
            );
        }
    }
}

#[test]
fn system_tools_fall_back_to_path_on_every_platform() {
    assert_eq!(
        ffmpeg_tools::resolve("ffprobe", false, None, None),
        Path::new("ffprobe")
    );
    assert_eq!(
        ffmpeg_tools::resolve("ffmpeg", true, None, None),
        Path::new("ffmpeg.exe")
    );
}

#[test]
fn empty_environment_settings_do_not_mask_path() {
    assert_eq!(
        ffmpeg_tools::resolve("ffmpeg", false, Some(Path::new("")), Some(Path::new(""))),
        Path::new("ffmpeg")
    );
}

#[test]
fn resolved_fixture_tool_is_runnable() {
    let output = std::process::Command::new(ffmpeg_tools::tool("ffmpeg"))
        .arg("-version")
        .output()
        .expect("install FFmpeg tools or set FFMPEG_BIN/FFMPEG_DIR");
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).starts_with("ffmpeg version"));
}
