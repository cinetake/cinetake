use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use ct_engine::export::{ExportJob, ExportKind, OutputFit};
use ct_media::{AudioSettings, Container, MuxOptions, RateControl};
use ct_model::{FrameRate, Time};

pub struct Directory(pub PathBuf);
impl Directory {
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "bars-export-{}-{stamp}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        if let Ok(entries) = std::fs::read_dir(&self.0) {
            for entry in entries.flatten() {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        let _ = std::fs::remove_dir(&self.0);
    }
}

pub fn video(audio: Option<AudioSettings>) -> ExportKind {
    ExportKind::Video {
        encoder: "libx264rgb".into(),
        rate: RateControl::Quality(0),
        preset: Some("ultrafast".into()),
        keyframe_interval: None,
        audio,
        passes: Default::default(),
        software_fallback: None,
    }
}

pub fn job(path: PathBuf, kind: ExportKind) -> ExportJob {
    ExportJob {
        mux: MuxOptions {
            container: if matches!(kind, ExportKind::Gif) {
                Container::Gif
            } else {
                Container::Matroska
            },
            fast_start: false,
        },
        path,
        kind,
        range: (Time::from_seconds(1.0), Time::from_seconds(1.3)),
        size: [160, 120],
        frame_rate: FrameRate::new(10, 1),
        chapters: false,
        captions: Default::default(),
        fit: OutputFit::Contain,
        mark_synthetic: true,
    }
}
