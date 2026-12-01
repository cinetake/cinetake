use crate::{Time, ffmpeg_tools};
use ct_media::{MediaWriter, RateControl, VideoSettings, WriterOptions};
use ct_model::FrameRate;
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

pub struct Fixture {
    directory: PathBuf,
}

impl Fixture {
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let parent = Path::new(env!("CARGO_TARGET_TMPDIR"));
        std::fs::create_dir_all(parent).unwrap();
        for _ in 0..100 {
            let directory = parent.join(format!(
                "alpha-proxy-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match std::fs::create_dir(&directory) {
                Ok(()) => return Self { directory },
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => panic!("reserve owned alpha fixture: {e}"),
            }
        }
        panic!("unique alpha fixture directory")
    }
    pub fn path(&self, name: &str) -> PathBuf {
        self.directory.join(name)
    }

    pub fn video(&self, name: &str, size: [u32; 2], frames: &[Vec<u8>]) -> PathBuf {
        let path = self.path(name);
        let settings = VideoSettings {
            encoder: "ffv1".into(),
            width: size[0],
            height: size[1],
            frame_rate: FrameRate::new(25, 1),
            rate: RateControl::Quality(0),
            keyframe_interval: Some(1),
            preset: None,
        };
        let mut writer = MediaWriter::create_with_options(
            &path,
            Some(&settings),
            None,
            &[],
            None,
            &WriterOptions {
                preserve_alpha: true,
                ..Default::default()
            },
        )
        .unwrap();
        for frame in frames {
            writer.write_video(frame, size[0], size[1]).unwrap();
        }
        writer.finish().unwrap();
        path
    }

    pub fn selected(&self, alpha: &Path) -> PathBuf {
        let pixels = [31, 63, 127, 255].repeat(32);
        let opaque = self.video(
            "other.mkv",
            [8, 4],
            &[pixels.clone(), pixels.clone(), pixels],
        );
        let path = self.path("two-video.mkv");
        let result = std::process::Command::new(ffmpeg_tools::tool("ffmpeg"))
            .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-n", "-i"])
            .arg(opaque)
            .arg("-i")
            .arg(alpha)
            .args(["-map", "0:v:0", "-map", "1:v:0", "-c", "copy"])
            .arg(&path)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "generated multistream: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // This directory was exclusively reserved above; all native owners drop first.
        std::fs::remove_dir_all(&self.directory).expect("release owned alpha proxy files");
    }
}

pub fn literal_index(path: &Path, size: [u32; 2], alpha: bool) -> Vec<u8> {
    let mut bytes = if alpha { b"CTPXIDX2" } else { b"CTPXIDX1" }.to_vec();
    bytes.extend_from_slice(&0_u32.to_le_bytes());
    for n in size.into_iter().chain(size) {
        bytes.extend_from_slice(&n.to_le_bytes());
    }
    bytes.extend_from_slice(&Time::from_millis(1).0.to_le_bytes());
    bytes.extend_from_slice(&std::fs::metadata(path).unwrap().len().to_le_bytes());
    bytes.extend_from_slice(&1_u32.to_le_bytes());
    bytes.extend_from_slice(&0_i64.to_le_bytes());
    assert_eq!(bytes.len(), 56);
    bytes
}
