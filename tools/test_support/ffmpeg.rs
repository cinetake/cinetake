//! Shared integration-test tool discovery. The application links FFmpeg directly;
//! only fixture generation and independent output checks launch these executables.

use std::path::{Path, PathBuf};

/// Uses an explicit tool directory, the selected SDK, or the process search path.
/// `FFMPEG_BIN` only selects command-line tools; it does not configure the linker.
pub fn tool(program: &str) -> PathBuf {
    let bin = std::env::var_os("FFMPEG_BIN").map(PathBuf::from);
    let sdk = std::env::var_os("FFMPEG_DIR").map(PathBuf::from);
    resolve(program, cfg!(windows), bin.as_deref(), sdk.as_deref())
}

pub fn resolve(program: &str, windows: bool, bin: Option<&Path>, sdk: Option<&Path>) -> PathBuf {
    let executable = if windows {
        format!("{program}.exe")
    } else {
        program.into()
    };
    if let Some(bin) = bin.filter(|p| !p.as_os_str().is_empty()) {
        bin.join(executable)
    } else if let Some(sdk) = sdk.filter(|p| !p.as_os_str().is_empty()) {
        sdk.join("bin").join(executable)
    } else {
        executable.into()
    }
}
