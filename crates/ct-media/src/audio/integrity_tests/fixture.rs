use super::*;
use crate::{AudioSettings, MediaWriter};

pub(super) struct Fixture {
    pub(super) path: PathBuf,
    pub(super) samples: Vec<f32>,
}

impl Fixture {
    pub(super) fn new() -> Self {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "ct-audio-integrity-{}-{nonce}.wav",
            std::process::id()
        ));
        let fixture = Self {
            path,
            samples: (0..8192)
                .flat_map(|index| {
                    let left = 0.125 + index as f32 / 65_536.0;
                    [left, -left * 0.5]
                })
                .collect(),
        };
        let settings = AudioSettings {
            encoder: "pcm_f32le".into(),
            sample_rate: 48_000,
            channels: 2,
            bitrate: None,
        };
        let mut writer = MediaWriter::create(&fixture.path, None, Some(&settings), &[]).unwrap();
        writer.write_audio(&fixture.samples).unwrap();
        writer.finish().unwrap();
        fixture
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}
