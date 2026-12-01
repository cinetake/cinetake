//! Generated lossless stereo and a separate real-mixer reference path.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use ct_engine::audio_analysis::AudioAnalysis;
use ct_engine::mixer::OfflineMixer;
use ct_media::{AudioSettings, AudioStream, MediaWriter};
use ct_model::{Clip, ClipSource, Group, MediaId, MediaItem, Project, Time};

pub const RATE: u32 = 48_000;
pub const BUCKET: usize = 480;
static SERIAL: AtomicU64 = AtomicU64::new(0);

pub struct Fixture {
    directory: PathBuf,
    path: PathBuf,
    seconds: usize,
}

impl Fixture {
    pub fn new(seconds: usize) -> Self {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
        let directory = std::env::temp_dir().join(format!(
            "ct-level-evaluator-{}-{stamp}-{serial}",
            std::process::id()
        ));
        std::fs::create_dir(&directory).unwrap();
        let fixture = Self {
            path: directory.join("generated.mka"),
            directory,
            seconds,
        };
        let stream = AudioStream {
            settings: AudioSettings {
                encoder: "pcm_f32le".into(),
                sample_rate: RATE,
                channels: 2,
                bitrate: None,
            },
            title: None,
        };
        let mut writer = MediaWriter::create_recording(&fixture.path, &[], &[stream]).unwrap();
        let mut block = Vec::with_capacity(1024 * 2);
        let frames = seconds * RATE as usize;
        for from in (0..frames).step_by(1024) {
            block.clear();
            for index in from..(from + 1024).min(frames) {
                let phase = index % (2 * RATE as usize);
                // Binary fractions provide independent exact peak sentinels. The
                // loud-to-quiet step makes compressor release history observable.
                let [left, right] = match phase {
                    0..24_000 => [0.125, 0.03125],
                    24_000..43_200 => [0.875, 0.4375],
                    43_200..72_000 => [0.0625, 0.015625],
                    _ => [0.25, 0.5],
                };
                block.push(if index % 48 < 24 { left } else { -left });
                block.push(if index % 64 < 32 { right } else { -right });
            }
            writer.write_audio_to(0, &block).unwrap();
        }
        writer.finish().unwrap();
        fixture
    }

    pub fn project(&self) -> Project {
        let mut project = Project::default();
        let info = ct_media::probe(&self.path).unwrap();
        let stream = info.audio[0].index;
        project.media.push(MediaItem {
            id: MediaId(1),
            name: "generated stereo".into(),
            path: self.path.clone(),
            info,
            cursor: None,
            provenance: None,
        });
        let duration = Time::from_samples((self.seconds * RATE as usize) as i64, RATE);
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

impl Drop for Fixture {
    fn drop(&mut self) {
        // Remove only this fixture's exact generated file and empty directory.
        let _ = std::fs::remove_file(&self.path);
        let _ = std::fs::remove_dir(&self.directory);
    }
}

pub fn wrap(child: Project) -> Project {
    let end = child.timeline.end();
    let mut parent = child.clone();
    parent.timeline = Project::default().timeline;
    parent
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                end,
                ClipSource::Group(Box::new(Group {
                    timeline: child.timeline,
                    canvas: None,
                })),
                Time::ZERO,
                Some(end),
            ),
        )
        .unwrap();
    parent.timeline.validate().unwrap();
    parent.validate_media_references().unwrap();
    parent
}

pub fn reference_pcm(project: Arc<Project>, start: usize, frames: usize, pull: usize) -> Vec<f32> {
    project.timeline.validate().unwrap();
    project.validate_media_references().unwrap();
    let mut mixer = OfflineMixer::new(project, RATE).with_analysis(AudioAnalysis::new());
    let mut output = vec![0.0; frames * 2];
    let mut done = 0;
    while done < frames {
        let take = pull.min(frames - done);
        mixer.render(
            Time::from_samples((start + done) as i64, RATE),
            &mut output[done * 2..(done + take) * 2],
        );
        done += take;
    }
    output
}

pub fn peaks(pcm: &[f32]) -> Vec<[f32; 2]> {
    assert_eq!(pcm.len() % (BUCKET * 2), 0);
    pcm.as_chunks::<{ BUCKET * 2 }>()
        .0
        .iter()
        .map(|bucket| {
            let mut result = [0.0_f32; 2];
            for stereo in bucket.as_chunks::<2>().0 {
                result[0] = result[0].max(stereo[0].abs());
                result[1] = result[1].max(stereo[1].abs());
            }
            result
        })
        .collect()
}

pub fn near(actual: [f32; 2], expected: [f32; 2], context: &str) {
    for channel in 0..2 {
        assert!(actual[channel].is_finite());
        assert!(
            (actual[channel] - expected[channel]).abs() < 0.000_003,
            "{context}, channel {channel}: {actual:?} != {expected:?}"
        );
    }
}

pub fn at_bucket_end(count: usize) -> Time {
    Time::from_samples((count * BUCKET) as i64, RATE)
}
