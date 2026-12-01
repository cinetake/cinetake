//! A private test directory; successful tests prove cleanup, unwinding tries it.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub struct OwnedRecording {
    directory: PathBuf,
}

impl OwnedRecording {
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = Path::new(env!("CARGO_TARGET_TMPDIR"));
        std::fs::create_dir_all(root).unwrap();
        let directory = root.join(format!(
            "recording-oracle-{}-{stamp}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        // Creating a new directory proves ownership; never adopt an existing one.
        std::fs::create_dir(&directory).unwrap();
        Self { directory }
    }

    pub fn path(&self) -> PathBuf {
        self.directory.join("recording.mkv")
    }

    pub fn clean(self) {
        std::fs::remove_dir_all(&self.directory).expect("remove the private recording and sidecar");
        assert!(
            !self.directory.exists(),
            "no recorded pixels or input log retained"
        );
    }
}

impl Drop for OwnedRecording {
    fn drop(&mut self) {
        if self.directory.exists()
            && let Err(error) = std::fs::remove_dir_all(&self.directory)
        {
            eprintln!(
                "could not remove private test recording {}: {error}",
                self.directory.display()
            );
        }
    }
}
