use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::recovery::Registry;

pub struct Fixture {
    pub root: PathBuf,
    pub registry: Registry,
    pub output: PathBuf,
}

impl Fixture {
    pub fn new(label: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = loop {
            let serial = NEXT.fetch_add(1, Ordering::Relaxed);
            let candidate = std::env::temp_dir().join(format!(
                "ct-empty-start-{label}-{}-{stamp}-{serial}",
                std::process::id()
            ));
            match fs::create_dir(&candidate) {
                Ok(()) => break candidate,
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("create owned fixture: {error}"),
            }
        };
        Self {
            registry: Registry::new(root.join("registry")),
            output: root.join("recording.mkv"),
            root,
        }
    }

    pub fn clean(self) {
        let resolved = self.root.canonicalize().unwrap();
        let temporary = std::env::temp_dir().canonicalize().unwrap();
        assert_eq!(resolved.parent(), Some(temporary.as_path()));
        fs::remove_dir_all(&self.root).unwrap();
        assert!(!self.root.exists());
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if self.root.exists() {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
}
