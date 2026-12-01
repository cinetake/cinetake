//! Generated three-second source; no user recordings or devices.
use std::path::PathBuf;

use ct_model::{Clip, ClipId, ClipSource, MediaId, MediaItem, Project, Speed, Time};

pub struct Fixture {
    _directory: tempfile::TempDir,
    pub path: PathBuf,
}

impl Fixture {
    pub fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("generated-silence-review.wav");
        const RATE: u32 = 48_000;
        let data_len = 3 * RATE * 8;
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
        for frame in 0..3 * RATE {
            let sample: f32 = if (RATE..2 * RATE).contains(&frame) {
                if frame % 48 < 24 { 0.25 } else { -0.25 }
            } else {
                0.0
            };
            bytes.extend_from_slice(&sample.to_le_bytes());
            // Opposite polarity must not erase the audible middle second.
            bytes.extend_from_slice(&(-sample).to_le_bytes());
        }
        std::fs::write(&path, bytes).unwrap();
        Self {
            _directory: directory,
            path,
        }
    }

    pub fn project(&self) -> (Project, ClipId) {
        let mut project = Project::default();
        let info = ct_media::probe(&self.path).unwrap();
        let duration = info.duration;
        let stream = info.audio[0].index;
        project.media.push(MediaItem {
            id: MediaId(1),
            name: "Generated silence source".into(),
            path: self.path.clone(),
            info,
            cursor: None,
            provenance: None,
        });
        let mut clip = Clip::new(
            Time::from_seconds(5.0),
            Time::from_seconds(1.0),
            ClipSource::Media {
                media: MediaId(1),
                video_stream: None,
                audio_stream: Some(stream),
            },
            Time::from_millis(500),
            Some(duration),
        );
        clip.speed = Speed::from_factor(2.0);
        let id = project.timeline.insert_clip(0, clip).unwrap();
        project.timeline.validate().unwrap();
        project.validate_media_references().unwrap();
        (project, id)
    }
}
