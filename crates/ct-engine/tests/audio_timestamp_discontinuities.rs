//! Generated PCM keeps real timestamp discontinuities at their source positions.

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
const CHANGE_AT: usize = 3072;
const GAP: i64 = 4800;
const OVERLAP: i64 = -480;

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
    assert_eq!(data["streams"][0]["time_base"], "1/1000");
    data["packets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|packet| Time::from_millis(packet["pts"].as_i64().unwrap()))
        .collect()
}

struct Fixture {
    directory: PathBuf,
    files: Vec<PathBuf>,
    expected: Vec<f32>,
}

impl Fixture {
    fn new(at: usize, shift: i64) -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "ct-audio-discontinuity-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir(&directory).unwrap();
        let mut fixture = Self {
            files: vec![directory.join("generated.mka")],
            directory,
            expected: Vec::new(),
        };
        // Distinct binary fractions stay exact in f32 PCM and below limiting.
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
        // A known fixture packet size is asserted below; production must not
        // assume a fixed decoder frame size.
        for block in source.chunks(1024 * 2) {
            writer.write_audio_to(0, block).unwrap();
        }
        writer.finish().unwrap();
        let original = packet_times(fixture.path());
        assert_eq!(original[3], Time::from_millis(64));
        assert_eq!(original[8], Time::from_millis(171));

        if shift != 0 {
            assert_eq!(at % 3072, 0, "use an exact millisecond change boundary");
            let output = fixture.directory.join("retimed.mka");
            fixture.files.push(output.clone());
            let filter = format!("asetpts=PTS+gte(N\\,{at})*{shift}/{RATE}/TB");
            let status = Command::new(ffmpeg_tools::tool("ffmpeg"))
                .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-n", "-i"])
                .arg(&fixture.files[0])
                .args(["-map", "0:a:0", "-af"])
                .arg(filter)
                .args(["-c:a", "pcm_f32le"])
                .arg(&output)
                .status()
                .unwrap();
            assert!(status.success());
            let changed = packet_times(&output);
            assert_eq!(changed.len(), original.len());
            assert_eq!(&changed[..at / 1024], &original[..at / 1024]);
            assert_eq!(
                changed[at / 1024],
                Time::from_samples(at as i64 + shift, RATE),
                "the discontinuity is represented exactly in container time"
            );
        }

        // The decoded payload is verified, but never used as the timing oracle.
        let mut decoder = AudioDecoder::open(fixture.path(), None, RATE, 2).unwrap();
        let mut payload = Vec::new();
        while let Some(chunk) = decoder.next_chunk().unwrap() {
            payload.extend(chunk.samples);
        }
        drop(decoder);
        assert_eq!(payload.len(), source.len());
        assert_eq!(first_mismatch(&payload, &source), None);
        fixture.expected = source;
        if shift > 0 {
            fixture
                .expected
                .splice(at * 2..at * 2, std::iter::repeat_n(0.0, shift as usize * 2));
        } else if shift < 0 {
            // Already emitted source samples own overlapping time. A later
            // packet starts earlier, so its overlapping prefix is discarded.
            fixture.expected.drain(at * 2..(at + (-shift) as usize) * 2);
        }
        fixture
    }

    fn path(&self) -> &Path {
        self.files.last().unwrap()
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
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // Only this fixture's generated paths are owned; never remove recursively.
        for path in &self.files {
            let _ = std::fs::remove_file(path);
        }
        let _ = std::fs::remove_dir(&self.directory);
    }
}

fn render(mixer: &mut OfflineMixer, from: usize, frames: usize, pull: usize) -> Vec<f32> {
    let mut actual = vec![0.0; frames * 2];
    for (index, chunk) in actual.chunks_mut(pull * 2).enumerate() {
        mixer.render(
            Time::from_samples((from + index * pull) as i64, RATE),
            chunk,
        );
    }
    actual
}

fn first_mismatch(actual: &[f32], expected: &[f32]) -> Option<(usize, f32, f32)> {
    assert_eq!(actual.len(), expected.len());
    actual
        .iter()
        .zip(expected)
        .enumerate()
        .find_map(|(index, (&a, &e))| (a != e).then_some((index, a, e)))
}

fn compare(fixture: &Fixture, offset: usize, pulls: &[usize]) {
    for &pull in pulls {
        let mut mixer = OfflineMixer::new(Arc::new(fixture.project(offset)), RATE);
        let actual = render(&mut mixer, 0, 24_576, pull);
        let expected = &fixture.expected[offset * 2..(offset + 24_576) * 2];
        let mismatch = first_mismatch(&actual, expected);
        assert!(
            mismatch.is_none(),
            "offset {offset}, pull {pull}: first scalar mismatch {mismatch:?}"
        );
    }
}

#[test]
fn continuous_pcm_is_an_exact_control_at_both_output_pull_sizes() {
    let fixture = Fixture::new(0, 0);
    for offset in [0, 32, 1600] {
        compare(&fixture, offset, &[480, 137]);
    }
}

#[test]
fn a_gap_at_a_joint_packet_and_reader_boundary_is_a_control() {
    let fixture = Fixture::new(15_360, GAP);
    compare(&fixture, 0, &[480, 137]);
}

#[test]
fn a_buffered_real_gap_keeps_its_source_position_at_both_pull_sizes() {
    let fixture = Fixture::new(CHANGE_AT, GAP);
    compare(&fixture, 0, &[480, 137]);
}

#[test]
fn source_offsets_before_and_inside_a_buffered_gap_preserve_exact_pcm() {
    let fixture = Fixture::new(CHANGE_AT, GAP);
    for offset in [32, 1600, 2881, 3072, 7000, 7872] {
        compare(&fixture, offset, &[480, 137]);
    }
}

#[test]
fn a_buffered_overlap_keeps_earlier_audio_and_discards_only_the_later_prefix() {
    let fixture = Fixture::new(CHANGE_AT, OVERLAP);
    for offset in [0, 32, 1600, 2881] {
        compare(&fixture, offset, &[480, 137]);
    }
}

#[test]
fn forward_and_backward_seeks_across_a_gap_keep_the_same_reference() {
    let fixture = Fixture::new(CHANGE_AT, GAP);
    let mut mixer = OfflineMixer::new(Arc::new(fixture.project(0)), RATE);
    for from in [0, 32, 2800, 3300, 7800, 9000, 1600] {
        let actual = render(&mut mixer, from, 6000, 137);
        let expected = &fixture.expected[from * 2..(from + 6000) * 2];
        let mismatch = first_mismatch(&actual, expected);
        assert!(mismatch.is_none(), "seek {from}: {mismatch:?}");
    }
}
