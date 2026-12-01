//! Generated local audio shared by interruption tests; no audio device is opened.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use ct_media::{AudioSettings, AudioStream, MediaWriter};
use ct_model::{Clip, ClipSource, MediaId, MediaItem, Project, Time};

pub(crate) const RATE: u32 = 48_000;
pub(crate) const FRAMES: usize = 2 * RATE as usize;

pub(crate) struct Fixture {
    directory: PathBuf,
    path: PathBuf,
}

impl Fixture {
    pub(crate) fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "ct-engine-interrupt-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir(&directory).unwrap();
        let fixture = Self {
            path: directory.join("generated.mka"),
            directory,
        };
        // Distinct exact binary fractions stay below the limiter threshold.
        let source: Vec<_> = (0..FRAMES)
            .flat_map(|index| {
                let value = 0.0625 + index as f32 / 4_194_304.0;
                [value, -value * 0.5]
            })
            .collect();
        let stream = AudioStream {
            settings: AudioSettings {
                encoder: "pcm_f32le".into(),
                sample_rate: RATE,
                channels: 2,
                bitrate: None,
            },
            title: None,
        };
        let mut writer = MediaWriter::create_recording(fixture.path(), &[], &[stream]).unwrap();
        for block in source.chunks(1024 * 2) {
            writer.write_audio_to(0, block).unwrap();
        }
        writer.finish().unwrap();
        fixture
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn project(&self, offset: usize) -> Project {
        assert!(offset < FRAMES);
        let mut project = Project::default();
        let info = ct_media::probe(self.path()).unwrap();
        let stream = info.audio[0].index;
        project.media.push(MediaItem {
            id: MediaId(1),
            name: "generated".into(),
            path: self.path().to_owned(),
            info,
            cursor: None,
            provenance: None,
        });
        let source_len = Time::from_samples(FRAMES as i64, RATE);
        let source_in = Time::from_samples(offset as i64, RATE);
        project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    source_len - source_in,
                    ClipSource::Media {
                        media: MediaId(1),
                        video_stream: None,
                        audio_stream: Some(stream),
                    },
                    source_in,
                    Some(source_len),
                ),
            )
            .unwrap();
        project
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // Only the exact generated file and its empty directory are removed.
        let _ = std::fs::remove_file(&self.path);
        let _ = std::fs::remove_dir(&self.directory);
    }
}
