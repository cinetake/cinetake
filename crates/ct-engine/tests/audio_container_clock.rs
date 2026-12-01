//! Exact generated PCM distinguishes container timestamp rounding from source samples.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use ct_engine::mixer::OfflineMixer;
use ct_media::{AudioDecoder, AudioSettings, AudioStream, MediaWriter};
use ct_model::{Clip, ClipSource, MediaId, MediaItem, Project, Time};

#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;

const RATE: u32 = 48_000;
const FRAMES: usize = 65_536;
const GAP_AT: usize = 15_360;
const GAP_FRAMES: usize = 4_800;

/// Inspect the container independently; decoder clock fixes must not invalidate
/// the fixture's proof that its original packet timestamps are coarse.
fn packet_times(path: &Path) -> Vec<Time> {
    let output = Command::new(ffmpeg_tools::tool("ffprobe"))
        .args([
            "-v",
            "error",
            "-select_streams",
            "a:0",
            "-show_packets",
            "-show_streams",
            "-show_entries",
            "stream=time_base:packet=pts",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .unwrap();
    assert!(output.status.success());
    let data: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let (num, den) = data["streams"][0]["time_base"]
        .as_str()
        .unwrap()
        .split_once('/')
        .unwrap();
    let (num, den) = (num.parse::<i64>().unwrap(), den.parse::<i64>().unwrap());
    data["packets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|packet| Time::from_rational(packet["pts"].as_i64().unwrap(), num, den))
        .collect()
}

struct Fixture {
    directory: PathBuf,
    files: Vec<PathBuf>,
    expected: Vec<f32>,
}

impl Fixture {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory =
            std::env::temp_dir().join(format!("ct-container-clock-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&directory).unwrap();
        let mut fixture = Self {
            files: vec![directory.join("generated.mka")],
            directory,
            expected: vec![],
        };
        // Binary fractions preserve exact identity through f32 PCM and stay far
        // below the mixer's limiting threshold. Every source frame is distinct.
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
        let starts = packet_times(fixture.path());
        assert_eq!(starts[0], Time::ZERO);
        assert_eq!(
            starts[8],
            Time::from_millis(171),
            "fixture really has coarse Matroska PTS"
        );
        assert_ne!(starts[8], Time::from_samples(8192, RATE));
        let mut decoder = AudioDecoder::open(fixture.path(), None, RATE, 2).unwrap();
        while let Some(chunk) = decoder.next_chunk().unwrap() {
            fixture.expected.extend(chunk.samples);
        }
        drop(decoder);
        assert_eq!(fixture.expected, source, "sequential PCM payload is exact");
        fixture
    }

    fn path(&self) -> &Path {
        self.files.last().unwrap()
    }

    fn add_timestamp_gap(&mut self) {
        let output = self.directory.join("with-gap.mka");
        self.files.push(output.clone());
        let status = Command::new(ffmpeg_tools::tool("ffmpeg"))
            .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-n", "-i"])
            .arg(&self.files[0])
            .args([
                "-map",
                "0:a:0",
                "-af",
                "asetpts=PTS+gte(N\\,15360)*0.1/TB",
                "-c:a",
                "pcm_f32le",
            ])
            .arg(&output)
            .status()
            .unwrap();
        assert!(status.success());
        // The gap is at a joint packet/reader boundary, so preserving it is a
        // baseline control rather than relying on any future normalization.
        let mut decoder = AudioDecoder::open(&output, None, RATE, 2).unwrap();
        let mut payload = Vec::new();
        while let Some(chunk) = decoder.next_chunk().unwrap() {
            payload.extend(chunk.samples);
        }
        drop(decoder);
        assert_eq!(
            payload, self.expected,
            "retiming keeps every generated PCM sample"
        );
        let starts = packet_times(&output);
        assert_eq!(
            starts[GAP_AT / 1024],
            Time::from_samples((GAP_AT + GAP_FRAMES) as i64, RATE)
        );
        self.expected.splice(
            GAP_AT * 2..GAP_AT * 2,
            std::iter::repeat_n(0.0, GAP_FRAMES * 2),
        );
    }

    fn project(&self, offset: usize) -> Project {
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
        let source_len = Time::from_samples((self.expected.len() / 2) as i64, RATE);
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

    fn cleanup(mut self) {
        for path in self.files.drain(..) {
            std::fs::remove_file(path).unwrap();
        }
        std::fs::remove_dir(&self.directory).unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        for path in &self.files {
            let _ = std::fs::remove_file(path);
        }
        let _ = std::fs::remove_dir(&self.directory);
    }
}

fn render(mixer: &mut OfflineMixer, from: usize, frames: usize, pull: usize) -> Vec<f32> {
    let mut samples = vec![0.0; frames * 2];
    for (index, chunk) in samples.chunks_mut(pull * 2).enumerate() {
        mixer.render(
            Time::from_samples((from + index * pull) as i64, RATE),
            chunk,
        );
    }
    samples
}

fn mismatch(actual: &[f32], expected: &[f32]) -> Option<(usize, f32, f32)> {
    assert_eq!(actual.len(), expected.len());
    actual
        .iter()
        .zip(expected)
        .enumerate()
        .find_map(|(index, (&a, &e))| (a != e).then_some((index, a, e)))
}

fn compare_trim(offset: usize, pull: usize) {
    let fixture = Fixture::new();
    let mut mixer = OfflineMixer::new(Arc::new(fixture.project(offset)), RATE);
    let actual = render(&mut mixer, 0, 24_576, pull);
    drop(mixer);
    let found = mismatch(
        &actual,
        &fixture.expected[offset * 2..(offset + 24_576) * 2],
    );
    fixture.cleanup();
    assert!(
        found.is_none(),
        "offset {offset}, pull {pull}: first scalar mismatch {found:?}"
    );
}

#[test]
fn zero_offset_pcm_is_an_exact_control() {
    compare_trim(0, 480);
}

#[test]
fn trimmed_pcm_keeps_samples_when_a_rounded_packet_time_is_later() {
    compare_trim(32, 480);
}

#[test]
fn trimmed_pcm_keeps_samples_when_a_rounded_packet_time_is_earlier() {
    compare_trim(1600, 480);
}

#[test]
fn different_output_pulls_preserve_the_same_trimmed_pcm() {
    compare_trim(32, 137);
}

#[test]
fn forward_and_backward_mixer_seeks_keep_exact_source_samples() {
    let fixture = Fixture::new();
    let mut mixer = OfflineMixer::new(Arc::new(fixture.project(0)), RATE);
    let mut mismatches = Vec::new();
    for from in [0, 32, 1600, 30_000, 64] {
        let actual = render(&mut mixer, from, 6000, 480);
        if let Some(found) = mismatch(&actual, &fixture.expected[from * 2..(from + 6000) * 2]) {
            mismatches.push((from, found));
        }
    }
    drop(mixer);
    fixture.cleanup();
    assert!(mismatches.is_empty(), "seek mismatches: {mismatches:?}");
}

#[test]
fn a_real_timestamp_gap_is_not_concatenated_away() {
    let mut fixture = Fixture::new();
    fixture.add_timestamp_gap();
    let mut mixer = OfflineMixer::new(Arc::new(fixture.project(0)), RATE);
    let actual = render(&mut mixer, 0, 54_000, 480);
    drop(mixer);
    let found = mismatch(&actual, &fixture.expected[..54_000 * 2]);
    fixture.cleanup();
    assert!(
        found.is_none(),
        "real gap changed at scalar sample {found:?}"
    );
}
