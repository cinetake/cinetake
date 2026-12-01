use super::*;
use crate::{AudioSettings, AudioStream, MediaWriter};

pub(super) struct Fixture {
    pub(super) path: PathBuf,
    pub(super) samples: Vec<f32>,
    pub(super) rate: u32,
    pub(super) selected: usize,
}

impl Fixture {
    pub(super) fn new(rate: u32, matroska: bool) -> Self {
        Self::encoded(rate, matroska, "pcm_f32le")
    }

    pub(super) fn encoded(rate: u32, matroska: bool, codec: &str) -> Self {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let extension = if matroska { "mkv" } else { "wav" };
        let fixture = Self {
            path: std::env::temp_dir().join(format!(
                "ct-audio-coverage-{}-{nonce}.{extension}",
                std::process::id()
            )),
            samples: (0..16_384)
                .flat_map(|index| {
                    let value = 0.125 + (index % 8191) as f32 / 65_536.0;
                    [value, -value * 0.5]
                })
                .collect(),
            rate,
            selected: usize::from(matroska),
        };
        let settings = AudioSettings {
            encoder: codec.into(),
            sample_rate: rate,
            channels: 2,
            bitrate: (codec == "aac").then_some(192_000),
        };
        let mut writer = if matroska {
            let streams: Vec<_> = (0..2)
                .map(|_| AudioStream {
                    settings: settings.clone(),
                    title: None,
                })
                .collect();
            MediaWriter::create_recording(&fixture.path, &[], &streams).unwrap()
        } else {
            MediaWriter::create(&fixture.path, None, Some(&settings), &[]).unwrap()
        };
        for chunk in fixture.samples.chunks(254) {
            if matroska {
                writer.write_audio_to(0, &vec![0.5; chunk.len()]).unwrap();
            }
            writer.write_audio_to(fixture.selected, chunk).unwrap();
        }
        writer.finish().unwrap();
        fixture
    }

    pub(super) fn open(&self, output_rate: u32, policy: AudioDecodePolicy) -> AudioDecoder {
        AudioDecoder::open_with_policy(&self.path, Some(self.selected), output_rate, 2, policy)
            .unwrap()
    }

    pub(super) fn continuous(&self) -> AudioDecoder {
        self.open(self.rate, AudioDecodePolicy::RequireContinuousTiming)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

pub(super) fn read_all(decoder: &mut AudioDecoder) -> Vec<f32> {
    let mut result = Vec::new();
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        assert_eq!(
            chunk.pts,
            Time::from_samples((result.len() / 2) as i64, decoder.sample_rate())
        );
        result.extend(chunk.samples);
    }
    result
}
