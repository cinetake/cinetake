use ct_engine::{composition::build_scene, mixer::OfflineMixer, scene_cache::SceneCache};
use ct_model::cursor::{CursorRecord, CursorWriter, MouseButton};
use ct_model::{
    Clip, ClipSource, FrameRate, Group, MediaId, MediaInfo, MediaItem, Project, Speed, Time,
    VideoStreamInfo,
};
use ct_render::{ImageData, LayerContent};
use std::sync::Arc;

const RATE: u32 = 48_000;
#[path = "click_feedback/exports.rs"]
mod exports;
#[path = "click_feedback/playback.rs"]
mod playback;
#[path = "click_feedback/review.rs"]
mod review;
#[path = "click_feedback/target_scale.rs"]
mod target_scale;
fn t(s: f64) -> Time {
    Time::from_seconds(s)
}

fn project(name: &str) -> Project {
    let folder =
        std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("click-feedback-{name}"));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("source.ctcursor");
    let mut writer = CursorWriter::new(std::fs::File::create(&path).unwrap(), 100, 100).unwrap();
    writer
        .write(&CursorRecord::Move {
            t: Time::ZERO,
            x: 50.0,
            y: 50.0,
            image: 0,
            visible: true,
        })
        .unwrap();
    for (at, button, down) in [
        (0.25, MouseButton::Left, true),
        (0.3, MouseButton::Left, false),
        (0.65, MouseButton::Right, true),
    ] {
        writer
            .write(&CursorRecord::Click {
                t: t(at),
                x: 50.0,
                y: 50.0,
                button,
                down,
            })
            .unwrap();
    }
    writer.flush().unwrap();
    let mut p = Project::default();
    p.settings.canvas = [100, 100];
    p.settings.frame_rate = FrameRate::new(100, 1);
    p.media.push(MediaItem {
        id: MediaId(1),
        name: "Screen".into(),
        path: folder.join("screen.mkv"),
        cursor: Some(path),
        info: MediaInfo {
            duration: t(1.0),
            container: "mkv".into(),
            file_size: 0,
            is_still_image: false,
            audio: vec![],
            video: vec![VideoStreamInfo {
                index: 0,
                width: 100,
                height: 100,
                frame_rate: Some(FrameRate::new(100, 1)),
                codec: "ffv1".into(),
                pixel_format: "rgba".into(),
                rotation: 0,
                bit_rate: None,
                title: None,
            }],
        },
        provenance: None,
    });
    let mut clip = Clip::new(
        Time::ZERO,
        t(1.0),
        ClipSource::Media {
            media: MediaId(1),
            video_stream: Some(0),
            audio_stream: None,
        },
        Time::ZERO,
        Some(t(1.0)),
    );
    // JSON keeps this regression executable against the old model: ignored new
    // settings then produce silence and rings, rather than a compile failure.
    let mut value = serde_json::to_value(&clip.cursor).unwrap();
    value["click_sound"] = serde_json::json!({"volume":0.5});
    value["clicks"] = serde_json::json!({"left":[255,255,255,255],"right":[255,120,60,255],"radius":25.0,"duration":0.4,"style":"Target"});
    clip.cursor = serde_json::from_value(value).unwrap();
    p.timeline.insert_clip(0, clip).unwrap();
    p
}

fn audio(p: &Project, from: f64, duration: f64, chunk: usize) -> Vec<f32> {
    let mut mixer = OfflineMixer::new(Arc::new(p.clone()), RATE);
    let mut samples = vec![0.0; (duration * RATE as f64).round() as usize * 2];
    for (index, block) in samples.chunks_mut(chunk * 2).enumerate() {
        mixer.render(
            t(from) + Time::from_samples((index * chunk) as i64, RATE),
            block,
        );
    }
    samples
}
fn difference(a: &[f32], b: &[f32]) -> f32 {
    a.iter()
        .zip(b)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f32::max)
}
fn energy(samples: &[f32], from: f64, to: f64) -> f32 {
    samples[(from * RATE as f64) as usize * 2..(to * RATE as f64) as usize * 2]
        .iter()
        .map(|v| v * v)
        .sum()
}

#[test]
fn video_only_screen_plays_only_enabled_button_presses_at_their_samples() {
    let mut p = project("samples");
    let samples = audio(&p, 0.0, 1.0, 137);
    assert!(
        energy(&samples, 0.25, 0.29) > 0.001,
        "video-only screen needs generated click audio"
    );
    assert!(energy(&samples, 0.65, 0.69) > 0.001);
    assert_eq!(energy(&samples, 0.0, 0.25), 0.0);
    assert_eq!(
        energy(&samples, 0.30, 0.64),
        0.0,
        "button releases make no sound"
    );
    assert!(difference(&samples, &audio(&p, 0.0, 1.0, 997)) < 1e-6);
    assert!(
        difference(&samples[24_000..], &audio(&p, 0.25, 0.75, 401)) < 1e-6,
        "seek agrees with continuous playback"
    );
    p.timeline.tracks[0].clips[0].cursor = Default::default();
    assert!(audio(&p, 0.0, 1.0, 137).iter().all(|v| *v == 0.0));
}

#[test]
fn a_noop_split_keeps_the_click_tail_and_nested_speed_keeps_its_pitch() {
    let mut p = project("split");
    let expected = audio(&p, 0.0, 1.0, 251);
    assert!(energy(&expected, 0.25, 0.29) > 0.001);
    let id = p.timeline.tracks[0].clips[0].id;
    p.timeline.split(&[id], t(0.26)).unwrap();
    assert!(
        difference(&expected, &audio(&p, 0.0, 1.0, 317)) < 1e-6,
        "splitting through a click must preserve its tail"
    );
    let mut nested = project("nested");
    let timeline = nested.timeline.clone();
    nested.timeline = Default::default();
    nested.timeline.add_track(0);
    let mut wrapper = Clip::new(
        t(0.1),
        t(0.5),
        ClipSource::Group(Box::new(Group::new(timeline))),
        Time::ZERO,
        Some(t(1.0)),
    );
    wrapper.speed = Speed::from_factor(2.0);
    wrapper.audio.keep_pitch = false;
    wrapper.audio.pitch = 7.0;
    nested.timeline.insert_clip(0, wrapper).unwrap();
    let samples = audio(&nested, 0.0, 0.6, 227);
    assert!(energy(&samples, 0.225, 0.25) > 0.001);
    assert!(
        difference(&expected[24_000..26_400], &samples[21_600..24_000]) < 1e-6,
        "parent speed/pitch must not retime the synthetic waveform"
    );
}

#[test]
fn click_volume_obeys_envelopes_and_mutes_but_not_video_visibility() {
    let mut p = project("gain");
    let expected = audio(&p, 0.0, 1.0, 480);
    assert!(energy(&expected, 0.25, 0.29) > 0.001);
    p.timeline.tracks[0].hidden = true;
    p.timeline.tracks[0].volume = 0.5;
    p.timeline.tracks[0].clips[0].audio.volume.value = 0.5;
    let quarter: Vec<_> = expected.iter().map(|v| v * 0.25).collect();
    assert!(difference(&quarter, &audio(&p, 0.0, 1.0, 480)) < 1e-6);
    p.timeline.tracks[0].muted = true;
    assert!(audio(&p, 0.0, 1.0, 480).iter().all(|v| *v == 0.0));
    p.timeline.tracks[0].muted = false;
    p.timeline.tracks[0].clips[0].speed = Speed::STILL;
    assert!(audio(&p, 0.0, 1.0, 480).iter().all(|v| *v == 0.0));
}

#[test]
fn target_has_a_center_mark_distinct_from_the_existing_rings() {
    let mut p = project("target");
    let mut cache = SceneCache::new();
    let scene = build_scene(&p, t(0.3), 1.0, &mut cache, |_| {
        Some(ImageData {
            key: 1,
            serial: 1,
            width: 1,
            height: 1,
            rgba: Arc::new(vec![0, 0, 0, 255]),
        })
    });
    let effect = scene
        .layers
        .iter()
        .find_map(|layer| match &layer.content {
            LayerContent::PremultipliedImage(image) if image.width > 1 => Some(image),
            _ => None,
        })
        .unwrap();
    let center = ((effect.height / 2 * effect.width + effect.width / 2) * 4 + 3) as usize;
    assert!(
        effect.rgba[center] > 0,
        "target center is marked; a ring center is empty"
    );
    let target = effect.rgba.clone();
    p.timeline.tracks[0].clips[0].cursor.clicks = Some(Default::default());
    let scene = build_scene(&p, t(0.3), 1.0, &mut cache, |_| {
        Some(ImageData {
            key: 1,
            serial: 1,
            width: 1,
            height: 1,
            rgba: Arc::new(vec![0, 0, 0, 255]),
        })
    });
    let rings = scene
        .layers
        .iter()
        .find_map(|layer| match &layer.content {
            LayerContent::PremultipliedImage(image) if image.width > 1 => Some(image.rgba.clone()),
            _ => None,
        })
        .unwrap();
    assert_ne!(
        target, rings,
        "target uses its own artwork, not the ring raster"
    );
}

#[test]
fn trim_freeze_and_audio_only_siblings_keep_one_source_event_clock() {
    let mut p = project("clock-edits");
    let expected = audio(&p, 0.0, 1.0, 480);
    let mut sound = p.timeline.tracks[0].clips[0].clone();
    sound.source = ClipSource::Media {
        media: MediaId(1),
        video_stream: None,
        audio_stream: Some(7),
    };
    p.timeline.add_track(1);
    p.timeline.insert_clip(1, sound).unwrap();
    assert!(
        difference(&expected, &audio(&p, 0.0, 1.0, 480)) < 1e-6,
        "R11 audio-only siblings must not duplicate feedback"
    );
    p.timeline.tracks.pop();
    p.timeline.freeze_frame(t(0.2), t(0.2)).unwrap();
    let frozen = audio(&p, 0.0, 1.2, 173);
    assert_eq!(energy(&frozen, 0.2, 0.4), 0.0);
    assert!(difference(&expected[24_000..26_400], &frozen[43_200..45_600]) < 1e-6);
    let mut trimmed = project("trim");
    let clip = &mut trimmed.timeline.tracks[0].clips[0];
    clip.source_in = t(0.3);
    clip.duration = t(0.4);
    let samples = audio(&trimmed, 0.0, 0.4, 137);
    assert_eq!(
        energy(&samples, 0.0, 0.35),
        0.0,
        "trimmed-off click cannot leak in"
    );
    assert!(energy(&samples, 0.35, 0.39) > 0.001);
}

#[test]
fn click_edits_invalidate_the_audio_buffer_without_changing_stream_semantics() {
    use ct_engine::mixer::{AudioChange, audio_change};
    let p = project("change");
    assert!(!p.timeline.tracks[0].clips[0].source.has_audio());
    let mut changed = p.clone();
    changed.timeline.tracks[0].clips[0]
        .cursor
        .click_sound
        .as_mut()
        .unwrap()
        .volume = 0.25;
    assert_eq!(audio_change(&p, &changed), AudioChange::Settings);
    changed.media[0].cursor = Some("another.ctcursor".into());
    assert_eq!(audio_change(&p, &changed), AudioChange::Layout);
    changed = p.clone();
    changed.timeline.tracks[0].clips[0].cursor.click_sound = None;
    assert_eq!(audio_change(&p, &changed), AudioChange::Layout);
    changed = p.clone();
    changed.timeline.tracks[0].clips[0]
        .cursor
        .clicks
        .as_mut()
        .unwrap()
        .style = ct_model::cursor_effects::ClickStyle::Rings;
    assert_eq!(audio_change(&p, &changed), AudioChange::None);
}
