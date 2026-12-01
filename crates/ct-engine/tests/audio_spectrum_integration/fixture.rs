//! Owned float WAV tones with a known frequency change after one second.
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use ct_model::{Clip, ClipSource, MediaId, MediaItem, Project, Time};

pub struct ToneFixture {
    directory: PathBuf,
    path: PathBuf,
    seconds: usize,
}

impl ToneFixture {
    pub fn new(seconds: usize, opposite: bool) -> Self {
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "ct-spectrum-source-{}-{stamp}-{}",
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&directory).unwrap();
        let fixture = Self {
            path: directory.join("generated.wav"),
            directory,
            seconds,
        };
        let mut writer = std::io::BufWriter::new(std::fs::File::create_new(&fixture.path).unwrap());
        const RATE: u32 = 48_000;
        let data_bytes = (seconds as u32) * RATE * 8;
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
        for frame in 0..seconds * RATE as usize {
            let phase = std::f64::consts::TAU * frame as f64 / 2_048.0;
            let bins = if (frame / RATE as usize).is_multiple_of(2) {
                [36.0, 84.0]
            } else {
                [211.0, 900.0]
            };
            let left = (0.25 * (bins[0] * phase).sin()) as f32;
            let right = if opposite {
                -left
            } else {
                (0.0625 * (bins[1] * phase).sin()) as f32
            };
            writer.write_all(&left.to_le_bytes()).unwrap();
            writer.write_all(&right.to_le_bytes()).unwrap();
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
            name: "generated spectrum tones".into(),
            path: self.path.clone(),
            info,
            cursor: None,
            provenance: None,
        });
        let duration = Time::from_seconds(self.seconds as f64);
        project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    duration,
                    ClipSource::Media {
                        media: MediaId(1),
                        video_stream: None,
                        audio_stream: Some(stream),
                    },
                    Time::ZERO,
                    Some(duration),
                ),
            )
            .unwrap();
        project.timeline.validate().unwrap();
        project.validate_media_references().unwrap();
        project
    }
}

impl Drop for ToneFixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        let _ = std::fs::remove_dir(&self.directory);
    }
}
