//! Nested groups preserve their composition, timing and independent runtime identities.

use ct_engine::{composition::build_scene, scene_cache::SceneCache};
use ct_model::{Clip, ClipSource, Group, Project, Speed, Time};
use ct_render::{Compositor, RenderTarget, headless_device};

fn color(start: f64, length: f64, rgba: [u8; 4]) -> Clip {
    Clip::new(
        Time::from_seconds(start),
        Time::from_seconds(length),
        ClipSource::Color(rgba),
        Time::ZERO,
        None,
    )
}

fn wrap(child: Project, start: f64) -> Project {
    let mut parent = child.clone();
    parent.timeline = Project::default().timeline;
    let end = child.timeline.end();
    parent
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::from_seconds(start),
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
    parent
}

#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;

fn media_project(video: bool) -> Project {
    use std::sync::OnceLock;
    static VIDEO: OnceLock<std::path::PathBuf> = OnceLock::new();
    static AUDIO: OnceLock<std::path::PathBuf> = OnceLock::new();
    let path = if video { &VIDEO } else { &AUDIO }
        .get_or_init(|| {
            let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("group-fixtures");
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join(if video { "ramp.mkv" } else { "tone.wav" });
            let args = if video {
                vec![
                    "-f",
                    "lavfi",
                    "-i",
                    "nullsrc=s=64x48:r=30:d=3,geq=lum='16+N*2':cb=128:cr=128",
                    "-c:v",
                    "ffv1",
                ]
            } else {
                vec![
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=frequency=440:sample_rate=48000:duration=3",
                    "-ac",
                    "2",
                    "-c:a",
                    "pcm_f32le",
                ]
            };
            assert!(
                std::process::Command::new(ffmpeg_tools::tool("ffmpeg"))
                    .args(["-v", "error", "-y"])
                    .args(args)
                    .arg(&path)
                    .status()
                    .unwrap()
                    .success()
            );
            path
        })
        .clone();
    let mut project = Project::default();
    project.settings.canvas = [64, 48];
    let info = ct_media::probe(&path).unwrap();
    project.media.push(ct_model::MediaItem {
        id: ct_model::MediaId(1),
        path,
        name: "fixture".into(),
        info: info.clone(),
        cursor: None,
        provenance: None,
    });
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Media {
                    media: ct_model::MediaId(1),
                    video_stream: video.then_some(0),
                    audio_stream: (!video).then_some(0),
                },
                Time::ZERO,
                Some(info.duration),
            ),
        )
        .unwrap();
    project
}

fn audio(project: &Project, from: f64, duration: f64, chunk: usize) -> Vec<f32> {
    let rate = 48_000;
    let mut mixer = ct_engine::mixer::OfflineMixer::new(std::sync::Arc::new(project.clone()), rate);
    let mut out = vec![0.0; (duration * rate as f64).round() as usize * 2];
    for (index, part) in out.chunks_mut(chunk * 2).enumerate() {
        mixer.render(
            Time::from_seconds(from) + Time::from_samples((index * chunk) as i64, rate),
            part,
        );
    }
    out
}

fn max_difference(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0, f32::max)
}

#[test]
fn nested_audio_preserves_mix_and_combines_parent_controls_without_extra_limiter() {
    let mut child = media_project(false);
    child.timeline.tracks[0].volume = 0.7;
    child.timeline.tracks[0].clips[0].audio.fade_in = Time::from_millis(150);
    child.timeline.tracks[0].clips[0].audio.volume.value = 0.6;
    let second = child.timeline.tracks[0].clips[0].clone();
    child.timeline.insert_clip(1, second.clone()).unwrap();
    child.timeline.tracks[1].volume = 0.25;
    child.timeline.add_track(2);
    child.timeline.insert_clip(2, second).unwrap();
    child.timeline.tracks[2].muted = true;
    let expected = audio(&child, 0.0, 1.7, 419);
    let mut group = wrap(wrap(child, 0.0), 0.0);
    assert!(max_difference(&expected, &audio(&group, 0.0, 1.7, 137)) < 1e-6);
    group.timeline.tracks[0].clips[0].audio.volume.value = 0.5;
    let half: Vec<_> = expected.iter().map(|sample| sample * 0.5).collect();
    assert!(max_difference(&half, &audio(&group, 0.0, 1.7, 511)) < 1e-6);
    group.timeline.tracks[0].muted = true;
    assert!(
        audio(&group, 0.0, 1.0, 419)
            .iter()
            .all(|sample| *sample == 0.0)
    );
    group.timeline.tracks[0].muted = false;
    group.timeline.tracks[0].clips[0].speed = Speed::STILL;
    assert!(
        audio(&group, 0.0, 1.0, 419)
            .iter()
            .all(|sample| *sample == 0.0)
    );
}

#[test]
fn group_audio_speed_seek_pitch_and_effects_match_an_equivalent_media_clip() {
    let child = media_project(false);
    let mut flat = child.clone();
    let mut grouped = wrap(child, 0.0);
    for project in [&mut flat, &mut grouped] {
        let clip = &mut project.timeline.tracks[0].clips[0];
        clip.speed = Speed::from_factor(2.0);
        clip.duration = Time::from_seconds(1.0);
        clip.audio.pitch = 3.0;
        clip.audio.effects.normalize = Some(ct_model::audio::Normalize { peak_db: -10.0 });
    }
    let expected = audio(&flat, 0.2, 0.7, 127);
    let actual = audio(&grouped, 0.2, 0.7, 401);
    assert!(
        max_difference(&expected, &actual) < 1e-4,
        "{}",
        max_difference(&expected, &actual)
    );
}

#[test]
fn copied_group_video_frames_have_scoped_ids_and_correct_nested_source_times() {
    let child = media_project(true);
    let mut parent = wrap(child, 0.0);
    parent.timeline.tracks[0].clips[0].duration = Time::from_seconds(1.0);
    let mut copy = parent.timeline.tracks[0].clips[0].clone();
    copy.source_in = Time::from_seconds(1.0);
    copy.transform.scale.value = 0.5;
    parent.timeline.insert_clip(1, copy).unwrap();
    let mut frames = ct_engine::export::ExportFrames::new((64, 48));
    let mut requested = Vec::new();
    let time = Time::from_seconds(0.25);
    let _scene = build_scene(&parent, time, 1.0, &mut SceneCache::new(), |id| {
        let frame = frames.frame(&parent, id, time).unwrap();
        requested.push((id, frame.rgba[0]));
        Some(frame)
    });
    assert_eq!(requested.len(), 2);
    assert_ne!(requested[0].0, requested[1].0);
    assert!(requested[1].1 > requested[0].1 + 50, "{requested:?}");
    let mut player =
        ct_engine::TimelinePlayer::new(std::sync::Arc::new(parent.clone()), None, || {});
    player.seek(time);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !player.frames_ready() {
        player.update();
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    for (id, pixel) in requested {
        assert_eq!(player.frame(id).unwrap().rgba[0], pixel);
    }
}

#[test]
fn nested_soft_captions_rebase_trim_speed_and_freeze() {
    let mut child = Project::default();
    child
        .timeline
        .insert_clip(0, color(0.0, 3.0, [0, 0, 0, 255]))
        .unwrap();
    child.timeline.captions.add(
        Time::from_seconds(0.5),
        Time::from_seconds(1.5),
        "Nested caption".into(),
    );
    let mut project = wrap(child, 2.0);
    let clip = &mut project.timeline.tracks[0].clips[0];
    clip.source_in = Time::from_seconds(0.5);
    clip.speed = Speed::from_factor(2.0);
    clip.duration = Time::from_seconds(1.0);
    let track = ct_engine::captions::subtitle_track(
        &project,
        (Time::ZERO, Time::from_seconds(4.0)),
        ct_media::SubtitleCodec::Srt,
    );
    assert_eq!(track.cues.len(), 1);
    assert_eq!(
        (track.cues[0].start, track.cues[0].end),
        (Time::from_seconds(2.0), Time::from_seconds(2.5))
    );
    project.timeline.tracks[0].clips[0].speed = Speed::STILL;
    let track = ct_engine::captions::subtitle_track(
        &project,
        (Time::ZERO, Time::from_seconds(4.0)),
        ct_media::SubtitleCodec::Srt,
    );
    assert_eq!(
        (track.cues[0].start, track.cues[0].end),
        (Time::from_seconds(2.0), Time::from_seconds(3.0))
    );
}

#[test]
fn grouping_keeps_child_transition_matte_and_caption_pixels() {
    use ct_model::matte::{Matte, MatteMode, MatteSource};
    use ct_model::transition::{Transition, TransitionKind};
    let mut child = Project::default();
    child.settings.canvas = [160, 90];
    let mut mask = color(0.0, 2.0, [255, 255, 255, 255]);
    mask.transform.scale.value = 0.6;
    child.timeline.insert_clip(0, mask).unwrap();
    child.timeline.tracks[0].hidden = true;
    let source = child.timeline.tracks[0].id;
    for (start, rgb) in [(0.0, [255, 0, 0, 255]), (1.0, [0, 255, 0, 255])] {
        let mut clip = color(start, 1.0, rgb);
        clip.effects.matte = Some(Matte {
            source: MatteSource::Track(source),
            mode: MatteMode::Alpha,
        });
        if start == 0.0 {
            clip.transitions.end = Some(Transition {
                easing: None,
                kind: TransitionKind::Fade,
                duration: Time::from_millis(400),
            });
        }
        child.timeline.insert_clip(1, clip).unwrap();
    }
    child
        .timeline
        .captions
        .add(Time::ZERO, Time::from_seconds(2.0), "Nested".into());
    child.timeline.captions.cues[0].style.text.size = 12.0;
    child.timeline.captions.cues[0].style.margin = 5.0;
    let grouped = wrap(child.clone(), 1.0);
    for time in [0.5, 0.95, 1.05, 1.6] {
        assert_eq!(pixels(&child, time), pixels(&grouped, time + 1.0));
    }
}

#[test]
fn actual_nested_video_and_audio_export_matches_preview_and_flat_reference() {
    use ct_engine::export::{ExportJob, ExportKind, export, render_frame};
    use ct_media::{AudioDecoder, AudioSettings, RateControl, VideoDecoder};
    let child = media_project(true);
    let original = render_frame(&child, Time::from_seconds(0.4), [64, 48], None).unwrap();
    let group = wrap(wrap(child, 0.0), 0.0);
    let preview = render_frame(&group, Time::from_seconds(0.4), [64, 48], None).unwrap();
    assert_eq!(original, preview);
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("group-exports");
    let mut job = ExportJob {
        path: dir.join("nested.mkv"),
        range: (Time::ZERO, Time::from_seconds(0.8)),
        size: [64, 48],
        frame_rate: ct_model::FrameRate::FPS_30,
        kind: ExportKind::Video {
            passes: Default::default(),
            software_fallback: None,
            encoder: "ffv1".into(),
            rate: RateControl::Quality(0),
            preset: None,
            keyframe_interval: None,
            audio: None,
        },
        chapters: false,
        mux: ct_media::MuxOptions {
            container: ct_media::Container::Matroska,
            fast_start: false,
        },
        fit: Default::default(),
        captions: Default::default(),
        mark_synthetic: true,
    };
    export(
        &group,
        &job,
        None,
        &std::sync::atomic::AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    let mut decoder = VideoDecoder::open(&job.path, None).unwrap();
    let decoded = decoder.frame_at(Time::from_seconds(0.4)).unwrap().unwrap();
    assert!(
        decoded
            .rgba
            .iter()
            .zip(preview)
            .all(|(a, b)| (*a as i16 - b as i16).abs() <= 2)
    );

    let flat = media_project(false);
    let expected = audio(&flat, 0.0, 0.8, 129);
    let group = wrap(flat, 0.0);
    job.path = dir.join("nested.wav");
    job.mux.container = ct_media::Container::Wav;
    job.kind = ExportKind::Audio(AudioSettings {
        encoder: "pcm_f32le".into(),
        sample_rate: 48_000,
        channels: 2,
        bitrate: None,
    });
    export(
        &group,
        &job,
        None,
        &std::sync::atomic::AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    let mut decoder = AudioDecoder::open(&job.path, None, 48_000, 2).unwrap();
    let mut actual = Vec::new();
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        actual.extend(chunk.samples);
    }
    assert_eq!(actual.len(), expected.len());
    assert!(max_difference(&actual, &expected) < 1e-6);
}

fn pixels(project: &Project, at: f64) -> Vec<u8> {
    let gpu = headless_device().unwrap();
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
    let target = RenderTarget::new(&gpu.device, project.settings.canvas);
    let scene = build_scene(
        project,
        Time::from_seconds(at),
        1.0,
        &mut SceneCache::new(),
        |_| None,
    );
    compositor.render(&scene, &target);
    target.read_rgba(&gpu.device, &gpu.queue)
}

#[test]
fn group_composes_children_transparently_before_parent_crop_and_opacity() {
    let mut child = Project::default();
    child.settings.canvas = [64, 48];
    child
        .timeline
        .insert_clip(0, color(0.0, 2.0, [255, 0, 0, 255]))
        .unwrap();
    let mut top = color(0.0, 2.0, [0, 255, 0, 255]);
    top.transform.scale.value = 0.5;
    child.timeline.insert_clip(1, top).unwrap();
    let original = pixels(&child, 0.5);
    let mut grouped = wrap(child, 1.0);
    assert_eq!(pixels(&grouped, 1.5), original);
    let group = &mut grouped.timeline.tracks[0].clips[0];
    group.transform.opacity.value = 0.5;
    group.transform.crop = ct_model::Animatable::constant([0.5, 0.0, 0.0, 0.0]);
    let image = pixels(&grouped, 1.5);
    assert_eq!(&image[(24 * 64 + 10) * 4..][..3], &[0, 0, 0]);
    assert!((image[(24 * 64 + 40) * 4 + 1] as i16 - 128).abs() <= 1);
}

#[test]
fn nested_speed_and_still_map_child_animation_in_local_time() {
    let mut child = Project::default();
    child.settings.canvas = [32, 32];
    child
        .timeline
        .insert_clip(0, color(0.0, 1.0, [255, 0, 0, 255]))
        .unwrap();
    child
        .timeline
        .insert_clip(0, color(1.0, 1.0, [0, 255, 0, 255]))
        .unwrap();
    let mut inner = wrap(child, 0.0);
    inner.timeline.tracks[0].clips[0].speed = Speed::from_factor(2.0);
    inner.timeline.tracks[0].clips[0].duration = Time::from_seconds(1.0);
    let mut outer = wrap(inner, 3.0);
    assert_eq!(&pixels(&outer, 3.25)[..3], &[255, 0, 0]);
    assert_eq!(&pixels(&outer, 3.75)[..3], &[0, 255, 0]);
    let group = &mut outer.timeline.tracks[0].clips[0];
    group.source_in = Time::from_seconds(0.75);
    group.speed = Speed::STILL;
    assert_eq!(&pixels(&outer, 3.1)[..3], &[0, 255, 0]);
    assert_eq!(pixels(&outer, 3.1), pixels(&outer, 3.9));
}
