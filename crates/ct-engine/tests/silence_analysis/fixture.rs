//! Small generated files owned and removed by this test fixture only.

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use ct_media::{AudioSettings, AudioStream, MediaWriter};

pub struct Fixture {
    directory: PathBuf,
    pub path: PathBuf,
}

impl Fixture {
    fn new(extension: &str) -> Self {
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "ct-silence-source-{}-{stamp}-{}",
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&directory).unwrap();
        Self {
            path: directory.join(format!("generated.{extension}")),
            directory,
        }
    }

    pub fn wave(rate: u32, frames: u32) -> Self {
        let fixture = Self::new("wav");
        let mut writer = std::io::BufWriter::new(std::fs::File::create_new(&fixture.path).unwrap());
        let data_bytes = frames * 8;
        writer.write_all(b"RIFF").unwrap();
        writer.write_all(&(36 + data_bytes).to_le_bytes()).unwrap();
        writer.write_all(b"WAVEfmt ").unwrap();
        writer.write_all(&16_u32.to_le_bytes()).unwrap();
        writer.write_all(&3_u16.to_le_bytes()).unwrap();
        writer.write_all(&2_u16.to_le_bytes()).unwrap();
        writer.write_all(&rate.to_le_bytes()).unwrap();
        writer.write_all(&(rate * 8).to_le_bytes()).unwrap();
        writer.write_all(&8_u16.to_le_bytes()).unwrap();
        writer.write_all(&32_u16.to_le_bytes()).unwrap();
        writer.write_all(b"data").unwrap();
        writer.write_all(&data_bytes.to_le_bytes()).unwrap();
        for index in 0..frames {
            let value: f32 = if (rate * 3 / 10..rate * 7 / 10).contains(&index) {
                if index % 48 < 24 { 0.25 } else { -0.25 }
            } else {
                0.0
            };
            // Opposite polarity must not cancel in the silence detector.
            for sample in [value, -value] {
                writer.write_all(&sample.to_le_bytes()).unwrap();
            }
        }
        writer.flush().unwrap();
        drop(writer);
        fixture
    }

    pub fn aac_matroska() -> Self {
        let fixture = Self::new("mkv");
        let streams = (0..2)
            .map(|_| AudioStream {
                settings: AudioSettings {
                    encoder: "aac".into(),
                    sample_rate: 48_000,
                    channels: 2,
                    bitrate: Some(192_000),
                },
                title: None,
            })
            .collect::<Vec<_>>();
        let mut writer = MediaWriter::create_recording(&fixture.path, &[], &streams).unwrap();
        for from in (0..48_000).step_by(1024) {
            let frames = (48_000 - from).min(1024);
            let quiet = vec![0.0; frames * 2];
            let sound = (from..from + frames)
                .flat_map(|index| {
                    let value =
                        (index as f32 * std::f32::consts::TAU * 440.0 / 48_000.0).sin() * 0.25;
                    [value, -value]
                })
                .collect::<Vec<_>>();
            writer.write_audio_to(0, &quiet).unwrap();
            writer.write_audio_to(1, &sound).unwrap();
        }
        writer.finish().unwrap();
        fixture
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        let _ = std::fs::remove_dir(&self.directory);
    }
}
