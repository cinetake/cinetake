use super::*;

pub(super) struct BatchFixture {
    _directory: tempfile::TempDir,
    pub path: std::path::PathBuf,
}

impl BatchFixture {
    pub fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("generated-three-quiet-spans.wav");
        const RATE: u32 = 48_000;
        let size = 5 * RATE * 8;
        let mut bytes = Vec::with_capacity(44 + size as usize);
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + size).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16_u32.to_le_bytes());
        bytes.extend_from_slice(&3_u16.to_le_bytes());
        bytes.extend_from_slice(&2_u16.to_le_bytes());
        bytes.extend_from_slice(&RATE.to_le_bytes());
        bytes.extend_from_slice(&(RATE * 8).to_le_bytes());
        bytes.extend_from_slice(&8_u16.to_le_bytes());
        bytes.extend_from_slice(&32_u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&size.to_le_bytes());
        for frame in 0..5 * RATE {
            let sample: f32 = if !(frame / RATE).is_multiple_of(2) {
                if frame % 48 < 24 { 0.25 } else { -0.25 }
            } else {
                0.0
            };
            bytes.extend_from_slice(&sample.to_le_bytes());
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
        project.media.push(ct_model::MediaItem {
            id: MediaId(1),
            name: "Generated batch source".into(),
            path: self.path.clone(),
            info,
            cursor: None,
            provenance: None,
        });
        let mut clip = Clip::new(
            ms(5_000),
            ms(2_000),
            ClipSource::Media {
                media: MediaId(1),
                video_stream: None,
                audio_stream: Some(stream),
            },
            ms(500),
            Some(duration),
        );
        clip.speed = Speed::from_factor(2.0);
        let id = project.timeline.insert_clip(0, clip).unwrap();
        (project, id)
    }
}
