//! Test-owned file replacement with stable path, length and probe metadata.
use std::path::PathBuf;

use ct_model::{Annotation, Clip, ClipSource, MediaId, MediaItem, Project, Time};

const RATE: u32 = 48_000;

pub(crate) struct Fixture {
    _directory: tempfile::TempDir,
    pub path: PathBuf,
}

impl Fixture {
    pub fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("generated.wav");
        Self {
            _directory: directory,
            path,
        }
    }

    pub fn write(&self, left: f32) {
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
            let value = if frame % 48 < 24 { left } else { -left };
            bytes.extend_from_slice(&value.to_le_bytes());
            bytes.extend_from_slice(&(value * 0.5).to_le_bytes());
        }
        // Only this fixture's own generated file is replaced.
        std::fs::write(&self.path, bytes).unwrap();
    }

    pub fn assert_new_bytes(&self) {
        let mut decoder = ct_media::AudioDecoder::open(&self.path, None, RATE, 2).unwrap();
        let first = decoder.next_chunk().unwrap().unwrap();
        assert_eq!(&first.samples[..2], &[-0.03125, -0.015625]);
        let mut frames = first.samples.len() / 2;
        while let Some(chunk) = decoder.next_chunk().unwrap() {
            frames += chunk.samples.len() / 2;
        }
        assert_eq!(frames, RATE as usize);
    }

    pub fn project(&self) -> Project {
        let mut project = Project::default();
        let info = ct_media::probe(&self.path).unwrap();
        let duration = info.duration;
        let stream = info.audio[0].index;
        project.media.push(MediaItem {
            id: MediaId(1),
            // replace_media canonicalizes to the file name. Start canonical so
            // successful replacement is an exactly equal model/history operation.
            name: self
                .path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned(),
            path: self.path.clone(),
            info,
            cursor: None,
            provenance: None,
        });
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
        project
            .timeline
            .insert_clip(
                1,
                Clip::new(
                    Time::ZERO,
                    duration,
                    ClipSource::Annotation(Box::new(Annotation::audio_level_bars())),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        project.timeline.validate().unwrap();
        project.validate_media_references().unwrap();
        project
    }
}
