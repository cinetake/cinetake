use super::*;
use std::fs::{File, FileTimes};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime};

pub(super) fn waveform(value: u8) -> Result<Waveform, String> {
    Ok(Waveform {
        buckets_per_second: 100,
        peaks: vec![value; 100],
    })
}

pub(super) fn image(value: u8) -> Result<VideoFrame, String> {
    Ok(VideoFrame {
        width: 2,
        height: 1,
        pts: Time::ZERO,
        rgba: vec![value; 8],
    })
}

pub(super) struct Fixture {
    pub source: PathBuf,
    pub config: CacheConfig,
    modified: SystemTime,
    _directory: tempfile::TempDir,
}

impl Fixture {
    pub fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("equal-stamp.bin");
        std::fs::write(&source, b"old payload!").unwrap();
        let modified = source.metadata().unwrap().modified().unwrap();
        let config = CacheConfig {
            directory: directory.path().join("cache"),
            max_bytes: 64 * 1024,
        };
        Self {
            source,
            config,
            modified,
            _directory: directory,
        }
    }

    pub fn cache(&self) -> MediaCache {
        Self::configured(&self.config)
    }

    pub fn configured(config: &CacheConfig) -> MediaCache {
        // Configure without an unrelated detached prune thread in this fixture.
        // Real cache operations and publication are unchanged; all workers below
        // are explicitly released/joined before the directory disappears.
        let cache = MediaCache::default();
        cache.config.lock().unwrap().value = Some(config.clone());
        cache
    }

    pub fn rewrite_equal_stamp(&self) {
        let before = Key::new(
            &self.source,
            Asset::Waveform {
                stream: 1,
                buckets: 100,
            },
        )
        .unwrap();
        std::fs::write(&self.source, b"new payload!").unwrap();
        File::options()
            .write(true)
            .open(&self.source)
            .unwrap()
            .set_times(FileTimes::new().set_modified(self.modified))
            .unwrap();
        let after = Key::new(
            &self.source,
            Asset::Waveform {
                stream: 1,
                buckets: 100,
            },
        )
        .unwrap();
        assert_eq!(
            before, after,
            "fixture must defeat the ordinary metadata stamp guard"
        );
    }

    pub fn revision_path(&self) -> PathBuf {
        revision::path(&self.config, &self.source.canonicalize().unwrap())
    }
}

/// Always releases the only barrier and joins before a panic can remove fixtures.
pub(super) struct Held {
    entered: Receiver<()>,
    release: Option<Sender<()>>,
    worker: Option<JoinHandle<Result<Waveform, String>>>,
}

impl Held {
    pub fn launch(
        work: impl FnOnce(Sender<()>, Receiver<()>) -> Result<Waveform, String> + Send + 'static,
    ) -> Self {
        let (entered, observed) = mpsc::channel();
        let (release, held) = mpsc::channel();
        let worker = std::thread::spawn(move || work(entered, held));
        Self {
            entered: observed,
            release: Some(release),
            worker: Some(worker),
        }
    }
    pub fn entered(&self) -> bool {
        self.entered.recv_timeout(Duration::from_secs(3)).is_ok()
    }
    pub fn finish(mut self) -> Result<Waveform, String> {
        self.release_and_join().expect("synthetic cache worker")
    }
    pub fn release_and_join(&mut self) -> std::thread::Result<Result<Waveform, String>> {
        if let Some(release) = self.release.take() {
            let _ = release.send(());
        }
        self.worker.take().unwrap().join()
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        if let Some(release) = self.release.take() {
            let _ = release.send(());
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
