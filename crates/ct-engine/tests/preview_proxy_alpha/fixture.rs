use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ct_engine::preview_sources::PreviewProxy;
use ct_model::{Clip, ClipId, ClipSource, MediaId, MediaInfo, MediaItem, Project, Time};

pub struct Fixture {
    directory: PathBuf,
    pub source: PathBuf,
    pub info: MediaInfo,
}

impl Fixture {
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "ct-alpha-preview-{}-{stamp}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&directory).unwrap();
        let source = directory.join("generated.mkv");
        let info = super::generated::write(&source, true);
        Self {
            directory,
            source,
            info,
        }
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.directory.join(name)
    }

    pub fn proxy(&self) -> PreviewProxy {
        let path = self.path("proxy.mkv");
        let index = ct_media::proxy::generate(
            &self.source,
            0,
            &path,
            ct_media::proxy::Limits {
                max_frames: 8,
                max_output_bytes: 32 * 1024 * 1024,
            },
            &|| false,
            |_| {},
        )
        .expect("alpha generation must support the real preview workflow");
        PreviewProxy::new(
            self.source.clone(),
            self.info.clone(),
            0,
            path,
            Arc::new(index),
            Arc::new(()),
        )
        .unwrap()
    }

    pub fn proxy_with_profile(&self, profile: ct_media::proxy::Profile) -> PreviewProxy {
        let path = self.path(&format!("profile-{}.mkv", profile.cache_id()));
        let index = ct_media::proxy::generate_with_profile(
            &self.source,
            0,
            &path,
            profile,
            ct_media::proxy::Limits {
                max_frames: 8,
                max_output_bytes: 32 * 1024 * 1024,
            },
            &|| false,
            |_| {},
        )
        .expect("explicit alpha profile must support the real preview workflow");
        PreviewProxy::new(
            self.source.clone(),
            self.info.clone(),
            0,
            path,
            Arc::new(index),
            Arc::new(()),
        )
        .unwrap()
    }

    pub fn project(&self) -> (Project, ClipId) {
        let mut project = Project::default();
        project.settings.canvas = super::generated::SIZE;
        project.settings.background = [16, 32, 64, 255];
        project.media.push(MediaItem {
            id: MediaId(1),
            path: self.source.clone(),
            name: "Generated alpha".into(),
            info: self.info.clone(),
            cursor: None,
            provenance: None,
        });
        let clip = Clip::new(
            Time::ZERO,
            Time::from_seconds(1.0),
            ClipSource::Media {
                media: MediaId(1),
                video_stream: Some(0),
                audio_stream: None,
            },
            Time::ZERO,
            Some(self.info.duration),
        );
        let id = project.timeline.insert_clip(0, clip).unwrap();
        (project, id)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        for name in [
            "generated.mkv",
            "proxy.mkv",
            "encoded.mkv",
            "profile-1.mkv",
            "profile-2.mkv",
            "profile-3.mkv",
        ] {
            let path = self.path(name);
            if path.exists() {
                let _ = std::fs::remove_file(path);
            }
        }
        let removed = std::fs::remove_dir(&self.directory);
        if !std::thread::panicking() {
            removed.expect("all generated decoder owners must be retired");
        }
    }
}

pub fn wait(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !ready() {
        assert!(
            Instant::now() < deadline,
            "generated alpha preview did not settle"
        );
        std::thread::yield_now();
    }
}

pub fn pixel(rgba: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let offset = ((y * width + x) * 4) as usize;
    rgba[offset..offset + 4].try_into().unwrap()
}

pub fn near(actual: [u8; 4], expected: [u8; 4], tolerance: u8) {
    assert!(
        actual
            .into_iter()
            .zip(expected)
            .all(|(a, b)| a.abs_diff(b) <= tolerance),
        "actual {actual:?}, expected {expected:?}, tolerance {tolerance}"
    );
}
