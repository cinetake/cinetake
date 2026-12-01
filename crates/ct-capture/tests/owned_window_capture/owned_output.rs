use std::ffi::c_void;
use std::fs::{self, OpenOptions};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> *mut c_void;
    fn IsProcessInJob(process: *mut c_void, job: *mut c_void, result: *mut i32) -> i32;
}

pub struct Directory(PathBuf);

impl Directory {
    pub fn from_runner() -> Result<Self, String> {
        if std::env::var("CT_OWNED_WINDOW_CAPTURE").as_deref() != Ok("1") {
            return Err("owned-window capture requires the explicit private-Job runner".into());
        }
        let mut in_job = 0;
        // This accidental-run guard is not a sandbox or proof of Job ownership;
        // the reviewed runner creates the private kill-on-close Job before resume.
        if unsafe { IsProcessInJob(GetCurrentProcess(), std::ptr::null_mut(), &mut in_job) } == 0
            || in_job == 0
        {
            return Err("owned-window capture must run inside the watchdog Job".into());
        }
        let path = PathBuf::from(
            std::env::var_os("CT_OWNED_WINDOW_OUTPUT_DIR")
                .ok_or("private output directory is missing")?,
        );
        if !path.is_absolute()
            || !path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("ct-owned-window-"))
        {
            return Err(
                "private output directory must have the runner's absolute owned name".into(),
            );
        }
        let metadata = fs::symlink_metadata(&path).map_err(|error| error.to_string())?;
        if !metadata.is_dir() || metadata.file_attributes() & 0x400 != 0 {
            return Err("private output directory is not an ordinary directory".into());
        }
        let directory = Self(path.canonicalize().map_err(|error| error.to_string())?);
        directory.assert_empty()?;
        Ok(directory)
    }

    pub fn assert_empty(&self) -> Result<(), String> {
        if fs::read_dir(&self.0)
            .map_err(|error| error.to_string())?
            .next()
            .is_some()
        {
            Err("owned output directory is not empty".into())
        } else {
            Ok(())
        }
    }

    pub fn reserve(&self) -> Result<Output, String> {
        self.assert_empty()?;
        let path = self.0.join("validated-patterns.mkv");
        // Reserve only a new owned file. The encoder may replace these own zero
        // bytes, never a pre-existing file or a caller's unrelated destination.
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|error| error.to_string())?;
        Ok(Output(Some(path)))
    }
}

pub struct Output(Option<PathBuf>);

impl Output {
    pub fn path(&self) -> &Path {
        self.0.as_deref().expect("owned output remains reserved")
    }

    pub fn remove(mut self) -> Result<(), String> {
        fs::remove_file(self.path()).map_err(|error| error.to_string())?;
        self.0 = None;
        Ok(())
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            // The parent runner checks cleanup independently, including panics or
            // a killed child; this best-effort path only names our reserved file.
            let _ = fs::remove_file(path);
        }
    }
}
