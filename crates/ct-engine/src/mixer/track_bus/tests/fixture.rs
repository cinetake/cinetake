//! Owned lossless fixtures and exact source samples; no devices or user files.
use super::*;
use ct_model::{Clip, ClipSource, MediaId, MediaItem};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static SERIAL: AtomicU64 = AtomicU64::new(0);

pub(in crate::mixer) struct Fixture {
    directory: PathBuf,
    path: PathBuf,
    pub source: Vec<f32>,
    extra: Vec<PathBuf>,
}

impl Fixture {
    pub fn new(frames: usize, sample: impl Fn(usize) -> [f32; 2]) -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
        let directory = std::env::temp_dir().join(format!(
            "ct-track-bus-{}-{nonce}-{serial}",
            std::process::id()
        ));
        std::fs::create_dir(&directory).unwrap();
        let fixture = Self {
            path: directory.join("generated.wav"),
            directory,
            source: (0..frames).flat_map(sample).collect(),
            extra: Vec::new(),
        };
        let file = std::fs::File::create_new(&fixture.path).unwrap();
        let mut writer = std::io::BufWriter::new(file);
        let data_bytes = (fixture.source.len() * 4) as u32;
        writer.write_all(b"RIFF").unwrap();
        writer.write_all(&(36 + data_bytes).to_le_bytes()).unwrap();
        writer.write_all(b"WAVEfmt ").unwrap();
        writer.write_all(&16_u32.to_le_bytes()).unwrap();
        writer.write_all(&3_u16.to_le_bytes()).unwrap();
        writer.write_all(&2_u16.to_le_bytes()).unwrap();
        writer.write_all(&RATE.to_le_bytes()).unwrap();
        writer.write_all(&(RATE * 8).to_le_bytes()).unwrap();
        writer.write_all(&8_u16.to_le_bytes()).unwrap();
        writer.write_all(&32_u16.to_le_bytes()).unwrap();
        writer.write_all(b"data").unwrap();
        writer.write_all(&data_bytes.to_le_bytes()).unwrap();
        for sample in &fixture.source {
            writer.write_all(&sample.to_le_bytes()).unwrap();
        }
        writer.flush().unwrap();
        drop(writer);
        fixture
    }

    pub fn project(&self) -> Project {
        let mut project = Project::default();
        let info = ct_media::probe(&self.path).unwrap();
        let stream = info.audio[0].index;
        project.media.push(MediaItem {
            id: MediaId(1),
            name: "generated track bus".into(),
            path: self.path.clone(),
            info,
            cursor: None,
            provenance: None,
        });
        let length = Time::from_samples((self.source.len() / 2) as i64, RATE);
        project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    length,
                    ClipSource::Media {
                        media: MediaId(1),
                        video_stream: None,
                        audio_stream: Some(stream),
                    },
                    Time::ZERO,
                    Some(length),
                ),
            )
            .unwrap();
        project
    }

    pub fn clicks(&mut self) -> PathBuf {
        use ct_model::cursor::{CursorRecord, CursorWriter, MouseButton};
        let path = self.directory.join("generated.ctcursor");
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .unwrap();
        self.extra.push(path.clone());
        let mut writer = CursorWriter::new(file, 320, 200).unwrap();
        writer
            .write(&CursorRecord::Click {
                t: Time::from_millis(10),
                x: 20.0,
                y: 20.0,
                button: MouseButton::Left,
                down: true,
            })
            .unwrap();
        writer.flush().unwrap();
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        for path in &self.extra {
            let _ = std::fs::remove_file(path);
        }
        let _ = std::fs::remove_file(&self.path);
        let _ = std::fs::remove_dir(&self.directory);
    }
}

pub(in crate::mixer) fn render(
    project: Project,
    track: TrackId,
    frames: usize,
    pull: usize,
) -> Vec<f32> {
    let mut mixer = TrackBusMixer::new(Arc::new(project), RATE, track).unwrap();
    let mut result = vec![99.0; frames * 2];
    for start in (0..frames).step_by(pull) {
        let end = (start + pull).min(frames);
        mixer
            .render_interruptible(start as u64, &mut result[start * 2..end * 2], || false)
            .unwrap();
    }
    assert_eq!(mixer.position(), frames as u64);
    result
}

pub(in crate::mixer) fn near(actual: &[f32], expected: &[f32], tolerance: f32) {
    assert_eq!(actual.len(), expected.len());
    for (index, (&actual, &expected)) in actual.iter().zip(expected).enumerate() {
        assert!(
            actual.is_finite() && (actual - expected).abs() <= tolerance,
            "sample {index}: {actual} != {expected} (tolerance {tolerance})"
        );
    }
}
