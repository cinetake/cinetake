//! Makes the FFmpeg DLLs available to `cargo run` and `cargo test`.
//!
//! Cargo adds library search paths that lie inside the target directory to `PATH`
//! when it runs binaries and tests. The DLLs are therefore linked (or copied) from the
//! SDK's `bin/` directory into `OUT_DIR`, which is announced as a search path. They are
//! also placed next to the executables (`target/<profile>/`) so the built application
//! can be started directly.

use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-env-changed=FFMPEG_DIR");
    // Build scripts run on the host. Only copy Windows runtime libraries when the
    // compilation target is Windows, including cross-compilation from another OS.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let Some(sdk) = std::env::var_os("FFMPEG_DIR").map(PathBuf::from) else {
        return;
    };
    let bin = sdk.join("bin");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR is set by cargo"));
    let Ok(entries) = std::fs::read_dir(&bin) else {
        return;
    };
    // OUT_DIR is target/<profile>/build/<pkg>-<hash>/out.
    let profile_dir = out.ancestors().nth(3).map(Path::to_path_buf);
    for entry in entries.flatten() {
        let path = entry.path();
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("dll"))
        {
            link_or_copy(&path, &out.join(entry.file_name()));
            if let Some(dir) = &profile_dir {
                link_or_copy(&path, &dir.join(entry.file_name()));
            }
        }
    }
    println!("cargo:rustc-link-search=native={}", out.display());
}

fn link_or_copy(from: &Path, to: &Path) {
    if to.exists() {
        return;
    }
    if std::fs::hard_link(from, to).is_err()
        && let Err(err) = std::fs::copy(from, to)
    {
        println!("cargo:warning=could not copy {}: {err}", from.display());
    }
}
