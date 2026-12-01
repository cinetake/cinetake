//! A small owned float WAV with asymmetric signed and boundary sentinels.

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use ct_model::{Clip, ClipSource, MediaId, MediaItem, Project, Time};

use super::support::{BUCKET, RATE};

pub struct SignedFixture {
    directory: PathBuf,
    path: PathBuf,
}

impl SignedFixture {
    pub fn new() -> Self {
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "ct-signed-envelope-{}-{stamp}-{}",
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&directory).unwrap();
        let fixture = Self {
            path: directory.join("generated.wav"),
            directory,
        };
        let file = std::fs::File::create_new(&fixture.path).unwrap();
        let mut writer = std::io::BufWriter::new(file);
        let data_bytes = 2 * RATE * 8;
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
        for index in 0..2 * RATE as usize {
            for value in signal(index) {
                writer.write_all(&value.to_le_bytes()).unwrap();
            }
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
            name: "generated signed stereo".into(),
            path: self.path.clone(),
            info,
            cursor: None,
            provenance: None,
        });
        let duration = Time::from_seconds(2.0);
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

fn signal(index: usize) -> [f32; 2] {
    match index {
        479 => [-0.75, 0.5],
        480 => [0.875, -0.625],
        _ => match index / BUCKET {
            0 => [0.125, -0.03125],
            1 => [-0.0625, 0.25],
            2 => [-0.25, -0.0625],
            3 => [0.5, 0.125],
            bucket => match bucket % 3 {
                0 => [0.125, -0.25],
                1 => [
                    if index % 48 < 24 { 0.0625 } else { -0.5 },
                    if index % 64 < 32 { 0.25 } else { -0.03125 },
                ],
                _ => [-0.125, 0.5],
            },
        },
    }
}

impl Drop for SignedFixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        let _ = std::fs::remove_dir(&self.directory);
    }
}
