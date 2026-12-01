//! Joint global-stream, source-clock, mixer and exported-PCM witnesses.
//! All media is generated; the literal cue/sample oracle does not call ClipClock.
use std::{
    fs,
    path::Path,
    sync::{Arc, atomic::AtomicBool},
    time::{Duration, Instant},
};

use ct_audio::ManualDevice;
use ct_engine::{
    TimelinePlayer,
    export::{ExportJob, ExportKind, export},
    mixer::{CHUNK_FRAMES, OfflineMixer},
    transcription::{ClipClock, RawSegment, admit_segments, read_audio},
};
use ct_media::{AudioSettings, Container, MuxOptions};
use ct_model::{Clip, ClipSource, FrameRate, MediaId, MediaItem, Project, Speed, Time};

#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;

#[path = "../../../tools/test_support/p4_long_joint_stream.rs"]
mod joint;

const RATE: u32 = 16_000;
const SOURCE_END: Time = Time(63_504_000_000); // 90 s / 1,440,000 samples.
const SOURCE_IN: Time = Time(49_744_800_000); // 70.5 s / 1,128,000 samples.
const SOURCE_OUT: Time = Time(51_861_600_000); // 73.5 s / 1,176,000 samples.
const START: Time = Time(2_116_800_000);

fn project(fixture: &joint::Fixture, stream: usize, speed: u32) -> Project {
    assert!([1, 2].contains(&stream) && [1, 2].contains(&speed));
    let mut project = Project::default();
    project.settings.sample_rate = RATE;
    project.settings.frame_rate = FrameRate::new(25, 1);
    project.settings.canvas = [320, 180];
    let item = MediaItem {
        id: MediaId(1),
        name: format!("literal long source global {stream}"),
        path: fixture.source(),
        info: ct_media::probe(&fixture.source()).unwrap(),
        cursor: None,
        provenance: None,
    };
    assert_eq!(item.info.video[0].index, 0);
    assert_eq!(
        item.info.audio.iter().map(|a| a.index).collect::<Vec<_>>(),
        [1, 2]
    );
    let mut clip = Clip::new(
        START,
        Time(2_116_800_000 / i64::from(speed)),
        ClipSource::Media {
            media: item.id,
            video_stream: Some(0),
            audio_stream: Some(stream),
        },
        SOURCE_IN,
        Some(SOURCE_END),
    );
    clip.speed = Speed::from_factor(f64::from(speed));
    clip.audio.keep_pitch = false;
    project.media.push(item);
    project.timeline.insert_clip(0, clip).unwrap();
    project
}
fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < deadline, "{what}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn offline(project: &Project, frames: usize) -> Vec<f32> {
    let mut mixer = OfflineMixer::new(Arc::new(project.clone()), RATE);
    let mut output = vec![0.0; frames * 2];
    for (block, samples) in output.chunks_mut(514).enumerate() {
        mixer.render(Time::from_samples((block * 257) as i64, RATE), samples);
    }
    output
}

fn full(device: &ManualDevice) -> bool {
    device.ready_frames() + CHUNK_FRAMES > device.capacity_frames()
}

fn manual(project: &Project, frames: usize) -> Vec<f32> {
    let (output, sink, mut device) = ct_audio::manual_output(RATE);
    let mut player = TimelinePlayer::new(Arc::new(project.clone()), Some((output, sink)), || {});
    wait("initial paused manual mixer fill", || full(&device));
    assert!(!player.is_playing());
    assert_eq!(player.position(), Time::ZERO);
    player.play();
    let mut result = vec![0.0; frames * 2];
    for callback in result.chunks_mut(CHUNK_FRAMES * 2) {
        wait("manual output owns enough queued frames", || {
            device.ready_frames() >= callback.len() / 2
        });
        device.pull(callback);
    }
    player.pause();
    assert!(!player.is_playing());
    assert_eq!(player.position(), Time::from_samples(frames as i64, RATE));
    result
}

fn export_pcm(project: &Project, path: &Path, end: Time) -> Vec<f32> {
    let job = ExportJob {
        path: path.into(),
        range: (Time::ZERO, end),
        size: [320, 180],
        frame_rate: FrameRate::new(25, 1),
        kind: ExportKind::Audio(AudioSettings {
            encoder: "pcm_f32le".into(),
            sample_rate: RATE,
            channels: 2,
            bitrate: None,
        }),
        chapters: false,
        mux: MuxOptions {
            container: Container::Wav,
            fast_start: false,
        },
        fit: Default::default(),
        captions: Default::default(),
        mark_synthetic: true,
    };
    export(project, &job, None, &AtomicBool::new(false), |_| {}).unwrap();
    // Parse the actual exported float-PCM bytes independently of AudioDecoder.
    let bytes = fs::read(path).unwrap();
    assert_eq!(&bytes[..4], b"RIFF");
    assert_eq!(&bytes[8..12], b"WAVE");
    let mut at = 12;
    let mut fmt = None;
    let mut data = None;
    while at + 8 <= bytes.len() {
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
        let end = at + 8 + size;
        assert!(end <= bytes.len());
        match &bytes[at..at + 4] {
            b"fmt " => fmt = Some(&bytes[at + 8..end]),
            b"data" => data = Some(&bytes[at + 8..end]),
            _ => {}
        }
        at = end + size % 2;
    }
    let fmt = fmt.unwrap();
    let tag = u16::from_le_bytes(fmt[..2].try_into().unwrap());
    if tag == 0xfffe {
        assert_eq!(u16::from_le_bytes(fmt[24..26].try_into().unwrap()), 3);
    } else {
        assert_eq!(tag, 3);
    }
    assert_eq!(u16::from_le_bytes(fmt[2..4].try_into().unwrap()), 2);
    assert_eq!(u32::from_le_bytes(fmt[4..8].try_into().unwrap()), RATE);
    assert_eq!(u16::from_le_bytes(fmt[14..16].try_into().unwrap()), 32);
    let (words, remainder) = data.unwrap().as_chunks::<4>();
    assert!(remainder.is_empty());
    words.iter().map(|word| f32::from_le_bytes(*word)).collect()
}

fn assert_paused_picture(project: &Project) {
    let id = project.timeline.tracks[0].clips[0].id;
    let mut player = TimelinePlayer::new(Arc::new(project.clone()), None, || {});
    for at in [
        Time(2_257_920_000),
        Time(2_328_480_000),
        Time(2_681_280_000),
    ] {
        player.seek(at); //3.2,3.3,3.8 seconds, independent of the cue mapper.
        wait("paused joint-source frame", || {
            player.update();
            player.frames_ready() && player.frame(id).is_some()
        });
        assert_eq!(player.position(), at);
        assert!(!player.is_playing());
        let frame = player.frame(id).unwrap();
        assert_eq!((frame.width, frame.height), (16, 16));
    }
}

fn raw_segments(stream: usize) -> Vec<RawSegment> {
    let windows = if stream == 1 {
        [(0, 4_000), (32_000, 36_000)]
    } else {
        [(8_000, 12_000), (24_000, 28_000)]
    };
    windows
        .into_iter()
        .enumerate()
        .map(|(i, (start, end))| RawSegment {
            start_sample: start,
            end_sample: end,
            text: format!("Global {stream} literal {i}"),
        })
        .collect()
}

fn literal_cues(stream: usize, speed: u32) -> [(Time, Time); 2] {
    match (stream, speed) {
        (1, 1) => [
            (Time(2_116_800_000), Time(2_293_200_000)),
            (Time(3_528_000_000), Time(3_704_400_000)),
        ],
        (1, 2) => [
            (Time(2_116_800_000), Time(2_205_000_000)),
            (Time(2_822_400_000), Time(2_910_600_000)),
        ],
        (2, 1) => [
            (Time(2_469_600_000), Time(2_646_000_000)),
            (Time(3_175_200_000), Time(3_351_600_000)),
        ],
        (2, 2) => [
            (Time(2_293_200_000), Time(2_381_400_000)),
            (Time(2_646_000_000), Time(2_734_200_000)),
        ],
        _ => panic!("fixture stream/speed"),
    }
}

fn assert_samples(samples: &[f32], stream: usize, speed: u32, name: &str) {
    if speed == 1 {
        assert_eq!(samples.len(), 96_000 * 2, "{name}");
        for (frame, actual) in samples.as_chunks::<2>().0.iter().enumerate() {
            let expected = match stream {
                1 if (48_000..52_000).contains(&frame) => -0.0625,
                1 if (80_000..84_000).contains(&frame) => 0.0625,
                2 if (56_000..60_000).contains(&frame) => 0.125,
                2 if (72_000..76_000).contains(&frame) => -0.25,
                _ => 0.0,
            };
            assert_eq!(
                *actual,
                [expected, expected],
                "{name} literal normal frame {frame}"
            );
        }
    } else {
        assert_eq!(samples.len(), 72_000 * 2, "{name}");
        // Same frozen existing retime tolerance and 32-frame edge exclusions.
        // These are interior event windows, not exact filter-boundary samples.
        let windows = if stream == 1 {
            [
                (0, 47_968, 0.0),
                (48_032, 49_968, -0.0625),
                (50_032, 63_968, 0.0),
                (64_032, 65_968, 0.0625),
                (66_032, 72_000, 0.0),
            ]
        } else {
            [
                (0, 51_968, 0.0),
                (52_032, 53_968, 0.125),
                (54_032, 59_968, 0.0),
                (60_032, 61_968, -0.25),
                (62_032, 72_000, 0.0),
            ]
        };
        for (start, end, expected) in windows {
            for frame in start..end {
                for channel in 0..2 {
                    let actual = samples[frame * 2 + channel];
                    assert!(
                        (actual - expected).abs() <= 1e-6,
                        "{name} frame {frame} ch{channel}: {actual}, expected {expected}"
                    );
                }
            }
        }
    }
}

#[test]
fn long_joint_selected_stream_crop_normal_double_preview_manual_and_export_keep_literal_clocks() {
    let fixture = joint::Fixture::new();
    let before = fs::read(fixture.source()).unwrap();
    for stream in [1, 2] {
        let audio =
            read_audio(&fixture.source(), stream, SOURCE_IN..SOURCE_OUT, &|| false).unwrap();
        assert_eq!(audio.frames, 48_000);
        assert_eq!(audio.origin, SOURCE_IN);
        assert_eq!(audio.source_frames, 1_128_000..1_176_000);
        assert_eq!(audio.source_timing.origin, Time::ZERO);
        assert_eq!(audio.source_timing.output_frames, 1_440_000);
        assert_eq!(audio.source_timing.end, SOURCE_END);
        let literal = if stream == 1 {
            joint::pcm_a()
        } else {
            joint::pcm_b()
        };
        assert_eq!(audio.pcm16, literal[1_128_000..1_176_000]);
        for speed in [1, 2] {
            let project = project(&fixture, stream, speed);
            let clip = &project.timeline.tracks[0].clips[0];
            let cues = admit_segments(
                &raw_segments(stream),
                &audio,
                ClipClock::from_clip(clip).unwrap(),
            )
            .unwrap();
            assert_eq!(
                cues.iter()
                    .map(|cue| (cue.start, cue.end))
                    .collect::<Vec<_>>(),
                literal_cues(stream, speed)
            );
            assert_paused_picture(&project);
            let (frames, end) = if speed == 1 {
                (96_000, Time(4_233_600_000))
            } else {
                (72_000, Time(3_175_200_000))
            };
            let export_path = fixture.path(&format!("global-{stream}-speed-{speed}.wav"));
            for (name, samples) in [
                ("offline", offline(&project, frames)),
                ("manual", manual(&project, frames)),
                ("export", export_pcm(&project, &export_path, end)),
            ] {
                assert_samples(&samples, stream, speed, name);
            }
        }
    }
    assert_eq!(fs::read(fixture.source()).unwrap(), before);
}
