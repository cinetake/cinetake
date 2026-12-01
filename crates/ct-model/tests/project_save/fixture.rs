use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Owns only a directory this process exclusively created; no existing directory
/// is adopted or removed. Fixtures add ordinary files/directories, never links.
pub struct OwnedDirectory(PathBuf);

impl OwnedDirectory {
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let parent = std::env::temp_dir().canonicalize().unwrap();
        assert!(parent.is_absolute());
        for _ in 0..64 {
            let path = parent.join(format!(
                "ct-project-save-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match std::fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("could not create private fixture: {error}"),
            }
        }
        panic!("private fixture name attempts exhausted");
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for OwnedDirectory {
    fn drop(&mut self) {
        let result = std::fs::remove_dir_all(&self.0);
        if !std::thread::panicking() {
            assert!(result.is_ok(), "private fixture cleanup failed: {result:?}");
        }
    }
}

pub fn entries(directory: &Path) -> Vec<String> {
    let mut entries: Vec<_> = std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    entries.sort();
    entries
}
