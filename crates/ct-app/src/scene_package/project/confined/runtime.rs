//! The private runtime of the confined process: a copy of the console binary and
//! of the libraries beside it, in a directory this application created.
//!
//! An AppContainer process can load only files its container may read. An
//! application unpacked anywhere in the user's folders is not such a place, and its
//! own directory is not this code's to re-permission. So the binaries are copied
//! once per version into the application's local data directory, and that copy may
//! be read and executed by every AppContainer: it holds nothing but the
//! application's own program files.

use super::{Runtime, SUBCOMMAND, refusal, windows};
use crate::scene_package::project::Report;
use sha2::{Digest, Sha256};
use std::{
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
};
use windows_sys::Win32::Storage::FileSystem::{FILE_GENERIC_EXECUTE, FILE_GENERIC_READ};

/// Marks a runtime directory whose every file was copied.
const COMPLETE: &str = "complete";

/// The runtime of the installed application: the console binary beside the running
/// program, copied below the application's local data directory.
pub fn installed() -> Result<Runtime, Report> {
    let missing = |what: &str| refusal("SBX-001", format!("No confined runtime: {what}."));
    let running = std::env::current_exe().map_err(|_| missing("the running program is unknown"))?;
    let directory = running
        .parent()
        .ok_or_else(|| missing("the program has no directory"))?;
    // The console binary carries the program's name with `-cli`; it may be the
    // running program itself.
    let stem = running
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default();
    let console = match stem.strip_suffix("-cli") {
        Some(_) => running.clone(),
        None => directory.join(format!("{stem}-cli.exe")),
    };
    let cache = crate::settings::app_dirs()
        .ok_or_else(|| missing("the application has no data directory"))?
        .data_local_dir()
        .join("scene-package-runtime");
    prepare(&console, directory, &cache, vec![SUBCOMMAND.into()])
}

/// Copies `executable` and every library of `libraries` into a directory of `cache`
/// named after exactly these files, unless that copy is already complete, and lets
/// AppContainer processes read and execute it. Other versions in `cache` are
/// removed: the cache is this application's own and holds one runtime.
pub(super) fn prepare(
    executable: &Path,
    libraries: &Path,
    cache: &Path,
    arguments: Vec<OsString>,
) -> Result<Runtime, Report> {
    let failed = |what: &str, error: io::Error| {
        refusal("SBX-001", format!("No confined runtime: {what}: {error}"))
    };
    let mut sources = vec![executable.to_owned()];
    let mut found: Vec<PathBuf> = fs::read_dir(libraries)
        .map_err(|e| failed("cannot list the libraries", e))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("dll"))
        })
        .collect();
    found.sort();
    sources.extend(found);
    // The name of the copy: what the files are called, how long they are and when
    // they were written. A new build is a new runtime.
    let mut identity = Sha256::new();
    for source in &sources {
        let metadata = fs::metadata(source).map_err(|e| failed("a program file is missing", e))?;
        let written = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |since| since.as_nanos());
        identity.update(source.file_name().unwrap_or_default().as_encoded_bytes());
        identity.update(metadata.len().to_le_bytes());
        identity.update(written.to_le_bytes());
    }
    let name: String = identity.finalize()[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let directory = cache.join(name);
    let executable = directory.join(executable.file_name().unwrap_or_default());
    let runtime = Runtime {
        directory: directory.clone(),
        executable,
        arguments,
    };
    if directory.join(COMPLETE).is_file() {
        return Ok(runtime);
    }
    fs::create_dir_all(cache).map_err(|e| failed("cannot create the cache", e))?;
    for other in fs::read_dir(cache)
        .map_err(|e| failed("cannot list the cache", e))?
        .flatten()
    {
        // Earlier versions, and a copy of this one that was never completed.
        let _ = fs::remove_dir_all(other.path());
    }
    fs::create_dir(&directory).map_err(|e| failed("cannot create the runtime", e))?;
    // The rule first, so that every file copied afterwards inherits it.
    let everyone = windows::every_container().map_err(|e| failed("no container group", e))?;
    windows::rule(
        &directory,
        everyone.as_ptr().cast_mut().cast(),
        Some(FILE_GENERIC_READ | FILE_GENERIC_EXECUTE),
    )
    .map_err(|e| failed("no access rule", e))?;
    for source in &sources {
        let target = directory.join(source.file_name().unwrap_or_default());
        fs::copy(source, target).map_err(|e| failed("cannot copy a program file", e))?;
    }
    fs::write(directory.join(COMPLETE), b"").map_err(|e| failed("cannot complete", e))?;
    Ok(runtime)
}
