use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use ct_model::{Clip, ClipSource, Group, MediaId, MediaItem, Project, Time};

const RATE: u32 = 48_000;

pub struct Fixture {
    root: PathBuf,
    pub path: PathBuf,
}

impl Fixture {
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "nested-analysis-{}-{stamp}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&root).unwrap();
        Self {
            path: root.join("generated.wav"),
            root,
        }
    }

    pub fn write(&self, left: f32) {
        // IEEE-float WAVE: fixed header/length, no encoder delay or lossy codec.
        let data_len = RATE * 2 * 4;
        let mut bytes = Vec::with_capacity(44 + data_len as usize);
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16_u32.to_le_bytes());
        bytes.extend_from_slice(&3_u16.to_le_bytes());
        bytes.extend_from_slice(&2_u16.to_le_bytes());
        bytes.extend_from_slice(&RATE.to_le_bytes());
        bytes.extend_from_slice(&(RATE * 8).to_le_bytes());
        bytes.extend_from_slice(&8_u16.to_le_bytes());
        bytes.extend_from_slice(&32_u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_len.to_le_bytes());
        for frame in 0..RATE {
            let sample = if frame % 48 < 24 { left } else { -left };
            bytes.extend_from_slice(&sample.to_le_bytes());
            bytes.extend_from_slice(&(sample * 0.5).to_le_bytes());
        }
        std::fs::write(&self.path, bytes).unwrap();
    }

    pub fn assert_decoded_peak(&self, expected: [f32; 2]) {
        let mut decoder = ct_media::AudioDecoder::open(&self.path, None, RATE, 2).unwrap();
        let mut peak = [0.0_f32; 2];
        let mut frames = 0;
        while let Some(chunk) = decoder.next_chunk().unwrap() {
            for pair in chunk.samples.as_chunks::<2>().0 {
                for channel in 0..2 {
                    peak[channel] = peak[channel].max(pair[channel].abs());
                }
                frames += 1;
            }
        }
        assert_eq!(frames, RATE as usize);
        assert_eq!(
            peak, expected,
            "the replacement contains the generated exact binary fractions"
        );
    }

    pub fn project(&self) -> Project {
        let mut project = Project::default();
        let info = ct_media::probe(&self.path).unwrap();
        let stream = info.audio[0].index;
        project.media.push(MediaItem {
            id: MediaId(1),
            name: "generated".into(),
            path: self.path.clone(),
            info,
            cursor: None,
            provenance: None,
        });
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_seconds(1.0),
            ClipSource::Media {
                media: MediaId(1),
                video_stream: None,
                audio_stream: Some(stream),
            },
            Time::ZERO,
            Some(Time::from_seconds(1.0)),
        );
        clip.audio.effects.normalize = Some(ct_model::audio::Normalize { peak_db: -12.0 });
        project.timeline.insert_clip(0, clip).unwrap();
        project
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        let _ = std::fs::remove_dir(&self.root);
    }
}

pub fn group(child: Project, normalize: Option<f32>) -> Project {
    let mut parent = child.clone();
    parent.timeline = Project::default().timeline;
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_seconds(1.0),
        ClipSource::Group(Box::new(Group {
            timeline: child.timeline,
            canvas: None,
        })),
        Time::ZERO,
        Some(Time::from_seconds(1.0)),
    );
    clip.audio.effects.normalize = normalize.map(|peak_db| ct_model::audio::Normalize { peak_db });
    parent.timeline.insert_clip(0, clip).unwrap();
    parent.timeline.validate().unwrap();
    parent
}

pub fn near(actual: [f32; 2], expected: [f32; 2], label: &str) {
    for channel in 0..2 {
        assert!(
            (actual[channel] - expected[channel]).abs() < 1e-5,
            "{label}: channel {channel}, actual {actual:?}, expected {expected:?}"
        );
    }
}
