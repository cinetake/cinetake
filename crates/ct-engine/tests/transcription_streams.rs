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
    transcription::{ClipClock, Cue, RawSegment, admit_segments, read_audio},
};
use ct_media::{AudioSettings, Container, MuxOptions};
use ct_model::{Clip, ClipSource, FrameRate, MediaId, MediaItem, Project, Speed, Time};

#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;

#[path = "../../../tools/test_support/p4_joint_stream.rs"]
mod joint;

const RATE: u32 = 16_000;
const SOURCE_END: Time = Time(2_822_400_000);
const START: Time = Time(2_116_800_000);
const SOURCE_IN: Time = Time(352_800_000);

fn project(fixture: &joint::Fixture, speed: u32) -> Project {
    assert!(speed == 1 || speed == 2);
    let mut project = Project::default();
    project.settings.sample_rate = RATE;
    project.settings.frame_rate = FrameRate::new(25, 1);
    project.settings.canvas = [320, 180];
    let item = MediaItem {
        id: MediaId(1),
        name: "literal selected stream B".into(),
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
            audio_stream: Some(2),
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

fn raw_segments() -> Vec<RawSegment> {
    vec![
        RawSegment {
            start_sample: 8_000,
            end_sample: 12_000,
            text: "Stream B first".into(),
        },
        RawSegment {
            start_sample: 24_000,
            end_sample: 28_000,
            text: "Stream B second".into(),
        },
    ]
}

#[test]
fn joint_selected_global_stream_start_trim_speed_and_ceil_crop_have_literal_clocks() {
    let fixture = joint::Fixture::new();
    let whole_b = read_audio(&fixture.source(), 2, Time::ZERO..SOURCE_END, &|| false).unwrap();
    let whole_a = read_audio(&fixture.source(), 1, Time::ZERO..SOURCE_END, &|| false).unwrap();
    assert_eq!(whole_b.pcm16, joint::pcm_b());
    assert_eq!(whole_a.pcm16, joint::pcm_a());
    assert_ne!(whole_a.pcm16, whole_b.pcm16);
    for prepared in [&whole_a, &whole_b] {
        assert_eq!(prepared.origin, Time::ZERO);
        assert_eq!(prepared.frames, 64_000);
        assert_eq!(prepared.source_timing.origin, Time::ZERO);
        assert_eq!(prepared.source_timing.end, SOURCE_END);
        assert_eq!(prepared.source_timing.output_frames, 64_000);
    }
    for index in [0, 99] {
        assert!(read_audio(&fixture.source(), index, Time::ZERO..SOURCE_END, &|| false).is_err());
    }
    let audio = read_audio(
        &fixture.source(),
        2,
        SOURCE_IN..Time(2_469_600_000),
        &|| false,
    )
    .unwrap();
    assert_eq!(audio.pcm16, joint::pcm_b()[8_000..56_000]);
    assert_eq!(audio.source_frames, 8_000..56_000);
    assert_eq!(audio.frames, 48_000);
    assert_eq!(audio.origin, SOURCE_IN);
    let project = project(&fixture, 2);
    let clip = &project.timeline.tracks[0].clips[0];
    let cues =
        admit_segments(&raw_segments(), &audio, ClipClock::from_clip(clip).unwrap()).unwrap();
    assert_eq!(
        cues,
        vec![
            Cue {
                start: Time(2_293_200_000),
                end: Time(2_381_400_000),
                text: "Stream B first".into()
            },
            Cue {
                start: Time(2_646_000_000),
                end: Time(2_734_200_000),
                text: "Stream B second".into()
            },
        ]
    );
    let mut normal = clip.clone();
    normal.speed = Speed::NORMAL;
    normal.duration = Time(2_116_800_000);
    let normal_cues = admit_segments(
        &raw_segments(),
        &audio,
        ClipClock::from_clip(&normal).unwrap(),
    )
    .unwrap();
    assert_eq!(
        (normal_cues[0].start, normal_cues[0].end),
        (Time(2_469_600_000), Time(2_646_000_000))
    );
    assert_eq!(
        (normal_cues[1].start, normal_cues[1].end),
        (Time(3_175_200_000), Time(3_351_600_000))
    );

    // The lower endpoint is one model tick beyond frame8000. Ceil at both ends
    // retains8001..56001, rather than truncating or rounding the first anchor.
    let tiny_offset = read_audio(
        &fixture.source(),
        2,
        Time(352_800_001)..Time(2_469_600_001),
        &|| false,
    )
    .unwrap();
    assert_eq!(tiny_offset.source_frames, 8_001..56_001);
    assert_eq!(tiny_offset.origin, Time(352_844_100));
    assert_eq!(tiny_offset.pcm16, joint::pcm_b()[8_001..56_001]);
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

fn expected_normal() -> Vec<f32> {
    // Own interval3..6s reads source0.5..3.5s. Mono is duplicated at full level.
    let b = joint::pcm_b();
    (0..96_000)
        .flat_map(|frame| {
            let sample = if frame >= 48_000 {
                f32::from(b[frame - 48_000 + 8_000]) / 32_768.0
            } else {
                0.0
            };
            [sample, sample]
        })
        .collect()
}

#[test]
fn joint_normal_speed_manual_mixer_and_export_match_every_literal_stereo_sample() {
    let fixture = joint::Fixture::new();
    let project = project(&fixture, 1);
    assert_paused_picture(&project);
    let expected = expected_normal();
    let mixed = offline(&project, 96_000);
    let played = manual(&project, 96_000);
    let exported = export_pcm(&project, &fixture.path("normal.wav"), Time(4_233_600_000));
    for (name, samples) in [("offline", mixed), ("manual", played), ("export", exported)] {
        assert_eq!(samples.len(), expected.len(), "{name}");
        for (index, (&actual, &wanted)) in samples.iter().zip(&expected).enumerate() {
            assert_eq!(actual, wanted, "{name} sample {index}");
        }
    }
}

fn assert_retimed_events(samples: &[f32], name: &str) {
    assert_eq!(samples.len(), 72_000 * 2, "{name}");
    // Fixed interior witnesses exclude32 frames (2ms) around the independently
    // known raw pulse edges; no claim of exact retiming-filter boundary shape.
    for (start, end, expected) in [
        (0, 51_968, 0.0),
        (52_032, 53_968, 0.125),
        (54_032, 59_968, 0.0),
        (60_032, 61_968, -0.25),
        (62_032, 72_000, 0.0),
    ] {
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

#[test]
fn joint_double_speed_manual_mixer_and_export_keep_literal_event_windows() {
    let fixture = joint::Fixture::new();
    let project = project(&fixture, 2);
    assert_paused_picture(&project);
    assert_retimed_events(&offline(&project, 72_000), "offline");
    assert_retimed_events(&manual(&project, 72_000), "manual");
    assert_retimed_events(
        &export_pcm(&project, &fixture.path("double.wav"), Time(3_175_200_000)),
        "export",
    );
}

#[test]
fn joint_paused_caption_pixels_and_encoded_video_keep_selected_audio_and_literal_intervals() {
    use ct_engine::{captions::CaptionExport, composition::build_scene, scene_cache::SceneCache};
    use ct_media::{AudioDecoder, RateControl, VideoDecoder};
    use ct_render::{Compositor, RenderTarget};

    let fixture = joint::Fixture::new();
    let source_bytes = fs::read(fixture.source()).unwrap();
    let mut project = project(&fixture, 2);
    let id = project.timeline.tracks[0].clips[0].id;
    let clock = ClipClock::from_clip(&project.timeline.tracks[0].clips[0]).unwrap();
    let audio = read_audio(&fixture.source(), 2, clock.source_range().unwrap(), &|| {
        false
    })
    .unwrap();
    let cues = admit_segments(&raw_segments(), &audio, clock).unwrap();
    assert_eq!(
        (cues[0].start, cues[0].end),
        (Time(2_293_200_000), Time(2_381_400_000))
    );
    assert_eq!(
        (cues[1].start, cues[1].end),
        (Time(2_646_000_000), Time(2_734_200_000))
    );
    for cue in cues {
        project.timeline.captions.add(cue.start, cue.end, cue.text);
    }
    for cue in &mut project.timeline.captions.cues {
        cue.style.text.size = 20.0;
        cue.style.margin = 12.0;
    }
    let before = project.clone();
    let gpu = ct_render::headless_device().unwrap();
    let target = RenderTarget::new(&gpu.device, [320, 180]);
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
    let mut cache = SceneCache::new();
    let mut player = TimelinePlayer::new(Arc::new(project.clone()), None, || {});
    let ink = |rgba: &[u8]| {
        rgba.as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[0] > 80 && p[1] > 80 && p[2] > 80)
            .count()
    };
    for (at, visible) in [
        (Time(2_257_920_000), false),
        (Time(2_328_480_000), true),
        (Time(2_681_280_000), true),
    ] {
        player.seek(at);
        wait("paused caption source frame", || {
            player.update();
            player.frames_ready() && player.frame(id).is_some()
        });
        let scene = build_scene(&project, at, 1.0, &mut cache, |clip| player.frame(clip));
        compositor.render(&scene, &target);
        let pixels = target.read_rgba(&gpu.device, &gpu.queue);
        if visible {
            assert!(ink(&pixels) > 100);
        } else {
            assert_eq!(ink(&pixels), 0);
        }
        assert_eq!(player.position(), at);
        assert!(!player.is_playing());
    }
    drop(player);

    let mut previous_audio = None;
    for (name, mode) in [
        ("video-off.mkv", CaptionExport::Off),
        ("video-burn.mkv", CaptionExport::BurnIn),
    ] {
        let job = ExportJob {
            path: fixture.path(name),
            range: (START, Time(3_175_200_000)),
            size: [320, 180],
            frame_rate: FrameRate::new(25, 1),
            kind: ExportKind::Video {
                encoder: "ffv1".into(),
                rate: RateControl::Quality(0),
                preset: None,
                keyframe_interval: Some(1),
                passes: Default::default(),
                software_fallback: None,
                audio: Some(AudioSettings {
                    encoder: "pcm_f32le".into(),
                    sample_rate: RATE,
                    channels: 2,
                    bitrate: None,
                }),
            },
            chapters: false,
            mux: MuxOptions {
                container: Container::Matroska,
                fast_start: false,
            },
            fit: Default::default(),
            captions: mode,
            mark_synthetic: true,
        };
        export(&project, &job, Some(&gpu), &AtomicBool::new(false), |_| {}).unwrap();
        let info = ct_media::probe(&job.path).unwrap();
        assert_eq!(info.video.len(), 1);
        assert_eq!(info.audio.len(), 1);
        assert_eq!(
            (info.audio[0].sample_rate, info.audio[0].channels),
            (RATE, 2)
        );
        let mut decoder = VideoDecoder::open(&job.path, Some(info.video[0].index)).unwrap();
        for index in 0..38 {
            let frame = decoder.next_frame().unwrap().expect("each published frame");
            assert_eq!([frame.width, frame.height], [320, 180]);
            assert_eq!(frame.pts, Time(index * 28_224_000));
            let visible = mode == CaptionExport::BurnIn
                && ((7..10).contains(&index) || (19..22).contains(&index));
            if visible {
                assert!(ink(&frame.rgba) > 100, "{name} frame{index}");
            } else {
                assert_eq!(ink(&frame.rgba), 0, "{name} frame{index}");
            }
        }
        assert!(decoder.next_frame().unwrap().is_none());
        let mut decoder =
            AudioDecoder::open(&job.path, Some(info.audio[0].index), RATE, 2).unwrap();
        let mut samples = vec![0.0; 48_000 * 2]; // Restore the literal3-second timeline prefix.
        while let Some(chunk) = decoder.next_chunk().unwrap() {
            samples.extend(chunk.samples);
        }
        assert_retimed_events(&samples, name);
        if let Some(previous) = previous_audio.replace(samples.clone()) {
            assert_eq!(
                previous, samples,
                "caption rendering cannot change published audio"
            );
        }
    }
    assert_eq!(project, before);
    assert_eq!(fs::read(fixture.source()).unwrap(), source_bytes);
}
