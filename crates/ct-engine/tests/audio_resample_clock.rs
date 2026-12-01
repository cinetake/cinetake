//! Converted PCM payload and its sample clock must agree in the public mixer.

use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use ct_engine::mixer::OfflineMixer;
use ct_media::{AudioDecoder, AudioSettings, MediaWriter};
use ct_model::{Clip, ClipSource, MediaId, MediaItem, Project, Time};

#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;

const RATES: [(u32, u32); 4] = [
    (44_100, 48_000),
    (48_000, 44_100),
    (48_000, 96_000),
    (96_000, 48_000),
];

struct Fixture {
    directory: PathBuf,
    path: PathBuf,
}

impl Fixture {
    fn new(rate: u32) -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory =
            std::env::temp_dir().join(format!("ct-converted-clock-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&directory).unwrap();
        let fixture = Self {
            path: directory.join("generated.wav"),
            directory,
        };
        let settings = AudioSettings {
            encoder: "pcm_f32le".into(),
            sample_rate: rate,
            channels: 2,
            bitrate: None,
        };
        let source: Vec<_> = (0..rate)
            .flat_map(|index| {
                let value = 0.0625 + index as f32 / 4_194_304.0;
                [value, -value * 0.5]
            })
            .collect();
        let mut writer = MediaWriter::create(&fixture.path, None, Some(&settings), &[]).unwrap();
        for block in source.chunks(1024 * 2) {
            writer.write_audio(block).unwrap();
        }
        writer.finish().unwrap();
        assert_eq!(first_mismatch(&fixture.decode(rate).0, &source), None);

        let output = Command::new(ffmpeg_tools::tool("ffprobe"))
            .args([
                "-v",
                "error",
                "-select_streams",
                "a:0",
                "-show_entries",
                "stream=time_base,sample_rate",
                "-of",
                "json",
            ])
            .arg(&fixture.path)
            .output()
            .unwrap();
        assert!(output.status.success());
        let data: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(data["streams"][0]["time_base"], format!("1/{rate}"));
        assert_eq!(data["streams"][0]["sample_rate"], rate.to_string());
        fixture
    }

    /// Payload is concatenated independently from the reported chunk positions.
    fn decode(&self, out_rate: u32) -> (Vec<f32>, Vec<(i64, i64)>) {
        let mut decoder = AudioDecoder::open(&self.path, None, out_rate, 2).unwrap();
        let mut payload = Vec::new();
        let mut positions = Vec::new();
        while let Some(chunk) = decoder.next_chunk().unwrap() {
            positions.push((
                chunk.pts.to_rational(1, i64::from(out_rate)),
                (payload.len() / 2) as i64,
            ));
            payload.extend(chunk.samples);
        }
        (payload, positions)
    }

    fn project(&self, timeline_offset: usize, out_rate: u32) -> Project {
        let mut project = Project::default();
        let info = ct_media::probe(&self.path).unwrap();
        let stream = info.audio[0].index;
        project.media.push(MediaItem {
            id: MediaId(1),
            name: "generated".into(),
            path: self.path.to_owned(),
            info,
            cursor: None,
            provenance: None,
        });
        project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::from_samples(timeline_offset as i64, out_rate),
                    Time::from_seconds(1.0),
                    ClipSource::Media {
                        media: MediaId(1),
                        video_stream: None,
                        audio_stream: Some(stream),
                    },
                    Time::ZERO,
                    Some(Time::from_seconds(1.0)),
                ),
            )
            .unwrap();
        project
    }

    fn cli_payload(&self, out_rate: u32) -> Vec<f32> {
        let output = Command::new(ffmpeg_tools::tool("ffmpeg"))
            .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-i"])
            .arg(&self.path)
            .args(["-map", "0:a:0", "-ar"])
            .arg(out_rate.to_string())
            .args(["-ac", "2", "-c:a", "pcm_f32le", "-f", "f32le", "pipe:1"])
            .output()
            .unwrap();
        assert!(output.status.success());
        let (words, tail) = output.stdout.as_chunks::<4>();
        assert!(tail.is_empty());
        words
            .iter()
            .map(|bytes| f32::from_le_bytes(*bytes))
            .collect()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        let _ = std::fs::remove_dir(&self.directory);
    }
}

fn first_mismatch(actual: &[f32], expected: &[f32]) -> Option<(usize, f32, f32)> {
    assert_eq!(actual.len(), expected.len());
    actual
        .iter()
        .zip(expected)
        .enumerate()
        .find_map(|(index, (&a, &e))| (a != e).then_some((index, a, e)))
}

fn compare_mixer(input_rate: u32, out_rate: u32) -> Vec<String> {
    let fixture = Fixture::new(input_rate);
    let (payload, _) = fixture.decode(out_rate);
    assert_eq!(payload.len(), out_rate as usize * 2);
    let mut failures = Vec::new();
    for timeline_offset in [0, 32] {
        let mut expected = vec![0.0; timeline_offset * 2];
        expected.extend_from_slice(&payload);
        for pull in [480, 137] {
            let mut mixer = OfflineMixer::new(
                Arc::new(fixture.project(timeline_offset, out_rate)),
                out_rate,
            );
            let mut actual = vec![0.0; expected.len()];
            for (index, chunk) in actual.chunks_mut(pull * 2).enumerate() {
                mixer.render(Time::from_samples((index * pull) as i64, out_rate), chunk);
            }
            if let Some(mismatch) = first_mismatch(&actual, &expected) {
                failures.push(format!(
                    "{input_rate}->{out_rate}, timeline offset {timeline_offset}, pull {pull}: {mismatch:?}"
                ));
            }
        }
    }
    failures
}

#[test]
fn unchanged_sample_rate_is_an_exact_mixer_control() {
    let failures = compare_mixer(48_000, 48_000);
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn converted_pcm_is_not_cut_or_padded_between_output_chunks() {
    let failures: Vec<_> = RATES
        .into_iter()
        .flat_map(|(input, output)| compare_mixer(input, output))
        .collect();
    assert!(
        failures.is_empty(),
        "converted PCM mismatches: {failures:?}"
    );
}

#[test]
fn converted_chunk_positions_follow_actual_output_frame_counts() {
    let mut failures = Vec::new();
    for (input, output) in RATES {
        let fixture = Fixture::new(input);
        let (_, positions) = fixture.decode(output);
        let mismatches: Vec<_> = positions
            .iter()
            .enumerate()
            .filter(|(_, (reported, counted))| reported != counted)
            .take(4)
            .collect();
        if !mismatches.is_empty() {
            failures.push(format!("{input}->{output}: {mismatches:?}"));
        }
    }
    assert!(failures.is_empty(), "output clock mismatches: {failures:?}");
}

#[test]
fn sequential_converted_payload_matches_independent_ffmpeg_output() {
    let mut failures = Vec::new();
    for (input, output) in RATES {
        let fixture = Fixture::new(input);
        let (actual, _) = fixture.decode(output);
        let expected = fixture.cli_payload(output);
        if let Some(mismatch) = first_mismatch(&actual, &expected) {
            failures.push(format!("{input}->{output}: {mismatch:?}"));
        }
    }
    assert!(
        failures.is_empty(),
        "independent payload mismatch: {failures:?}"
    );
}
