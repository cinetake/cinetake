//! Owned media and an actual worker dispatcher with deterministic queue boundaries.
use super::*;

pub(crate) struct Files {
    _directory: tempfile::TempDir,
    pub wave: PathBuf,
    pub image: PathBuf,
    pub config: crate::media_cache::CacheConfig,
}

impl Files {
    pub fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let wave = directory.path().join("generated.wav");
        let image = directory.path().join("generated.bmp");
        let config = crate::media_cache::CacheConfig {
            directory: directory.path().join("cache"),
            max_bytes: 1024 * 1024,
        };
        let files = Self {
            _directory: directory,
            wave,
            image,
            config,
        };
        files.write_wave(0.125);
        files.write_image([255, 0, 0]);
        files
    }

    pub fn write_wave(&self, sample: f32) {
        const RATE: u32 = 16_000;
        let size = RATE * 4;
        let mut bytes = Vec::with_capacity(44 + size as usize);
        bytes.extend(b"RIFF");
        bytes.extend((36 + size).to_le_bytes());
        bytes.extend(b"WAVEfmt ");
        bytes.extend(16_u32.to_le_bytes());
        bytes.extend(3_u16.to_le_bytes());
        bytes.extend(1_u16.to_le_bytes());
        bytes.extend(RATE.to_le_bytes());
        bytes.extend((RATE * 4).to_le_bytes());
        bytes.extend(4_u16.to_le_bytes());
        bytes.extend(32_u16.to_le_bytes());
        bytes.extend(b"data");
        bytes.extend(size.to_le_bytes());
        for _ in 0..RATE {
            bytes.extend(sample.to_le_bytes());
        }
        std::fs::write(&self.wave, bytes).unwrap();
    }

    pub fn write_image(&self, rgb: [u8; 3]) {
        // Four 24-bit pixels occupy a complete aligned BMP row.
        let mut bytes = Vec::with_capacity(78);
        bytes.extend(b"BM");
        bytes.extend(78_u32.to_le_bytes());
        bytes.extend(0_u32.to_le_bytes());
        bytes.extend(54_u32.to_le_bytes());
        bytes.extend(40_u32.to_le_bytes());
        bytes.extend(4_i32.to_le_bytes());
        bytes.extend(2_i32.to_le_bytes());
        bytes.extend(1_u16.to_le_bytes());
        bytes.extend(24_u16.to_le_bytes());
        bytes.extend(0_u32.to_le_bytes());
        bytes.extend(24_u32.to_le_bytes());
        bytes.extend([0; 16]);
        for _ in 0..8 {
            bytes.extend([rgb[2], rgb[1], rgb[0]]);
        }
        assert_eq!(bytes.len(), 78);
        std::fs::write(&self.image, bytes).unwrap();
    }

    pub fn project(&self) -> Project {
        let mut project = Project::default();
        for (id, path) in [
            (1, &self.wave),
            (2, &self.wave),
            (3, &self.image),
            (4, &self.image),
        ] {
            project.media.push(MediaItem {
                id: MediaId(id),
                name: path.file_name().unwrap().to_string_lossy().into_owned(),
                path: path.clone(),
                info: ct_media::probe(path).unwrap(),
                cursor: None,
                provenance: None,
            });
        }
        project
    }
}

pub(crate) fn stamp(path: &Path) -> (u64, std::time::SystemTime) {
    let metadata = path.metadata().unwrap();
    (metadata.len(), metadata.modified().unwrap())
}

pub(crate) fn restore_stamp(path: &Path, original: (u64, std::time::SystemTime)) {
    std::fs::OpenOptions::new()
        .write(true)
        .open(path)
        .unwrap()
        .set_times(std::fs::FileTimes::new().set_modified(original.1))
        .unwrap();
    assert_eq!(
        stamp(path),
        original,
        "the persistent source stamp is deliberately unchanged"
    );
}

pub(crate) struct Harness {
    pub library: MediaLibrary,
    pub ctx: Context,
    queued: Receiver<Job>,
    results: Sender<(u64, JobResult)>,
}

impl Harness {
    pub fn new(config: &crate::media_cache::CacheConfig) -> Self {
        let cache = crate::media_cache::MediaCache::default();
        cache.configure(Some(config.clone()));
        let (jobs, queued) = unbounded();
        let (results, receive) = unbounded();
        let library = MediaLibrary {
            cache,
            entries: Vec::new(),
            next_id: 1,
            reserved_ids: Default::default(),
            jobs,
            results: receive,
            cancel: Arc::new(AtomicBool::new(false)),
            ready: Vec::new(),
            next_generation: 0,
            settling: 0,
        };
        Self {
            library,
            ctx: Context::default(),
            queued,
            results,
        }
    }

    pub fn run(&mut self) -> Vec<VideoFrame> {
        let (send, jobs) = unbounded();
        for job in self.queued.try_iter() {
            send.send(job).unwrap();
        }
        drop(send);
        // This is the production worker, run until its closed test batch ends.
        // Every decoder has left the worker stack before run() returns.
        worker(
            jobs,
            self.results.clone(),
            self.ctx.clone(),
            self.library.cancel.clone(),
            self.library.cache.clone(),
        );
        let results: Vec<_> = self.library.results.try_iter().collect();
        let mut frames = Vec::new();
        for (_, result) in &results {
            if let JobResult::Thumbnail(_, Ok(frame)) = result {
                frames.push(frame.clone());
            }
        }
        for result in results {
            self.results.send(result).unwrap();
        }
        self.library.poll(&self.ctx);
        frames
    }

    pub(super) fn inject(&mut self, generation: u64, result: JobResult) {
        self.results.send((generation, result)).unwrap();
        self.library.poll(&self.ctx);
    }
}

pub(crate) fn assert_color(frame: &VideoFrame, rgba: [u8; 4]) {
    assert_eq!((frame.width, frame.height), (4, 2));
    assert_eq!(frame.rgba, rgba.repeat(8));
}
