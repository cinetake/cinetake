//! Caption entrance motion: layer pose at the phases of the animation, a fixed
//! stack, nested group clocks, exact rest after the animation and burn-in output.

use ct_engine::annotations::AnnotationCache;
use ct_engine::captions::{self, layers};
use ct_engine::composition::build_scene;
use ct_engine::scene_cache::SceneCache;
use ct_media::SubtitleCodec;
use ct_model::captions::{CaptionFade, CaptionId, CaptionMotion, CaptionMotionStyle};
use ct_model::{Clip, ClipSource, Group, Project, Time};
use ct_render::{Affine2, Compositor, Layer, LayerContent, RenderTarget};

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

/// A moving cue (bottom slot) and a stationary neighbour stacked above it.
fn project() -> (Project, CaptionId) {
    let mut project = Project::default();
    project.settings.canvas = [640, 360];
    project.settings.background = [16, 24, 32, 255];
    let track = &mut project.timeline.captions;
    let moving = track.add(ms(100), ms(1100), "Moving cue".into());
    track.add(ms(100), ms(1100), "Stationary neighbor".into());
    project.timeline.validate().unwrap();
    (project, moving)
}

fn serial(layer: &Layer) -> u64 {
    match &layer.content {
        LayerContent::PremultipliedImage(image) => image.serial,
        other => panic!("expected a caption raster, got {other:?}"),
    }
}

/// Independent oracle: the static slot scaled about its centre and moved by
/// `lift` caption heights.
fn posed(rest: Affine2, caption_height: f32, scale: f32, lift: f32) -> Affine2 {
    let center = [rest.tx + rest.a / 2.0, rest.ty + rest.d / 2.0];
    Affine2::rect(
        [center[0], center[1] + lift * caption_height],
        [rest.a * scale, rest.d * scale],
        0.0,
    )
}

fn close(actual: Affine2, expected: Affine2, label: &str) {
    for (a, e) in [
        (actual.a, expected.a),
        (actual.b, expected.b),
        (actual.c, expected.c),
        (actual.d, expected.d),
        (actual.tx, expected.tx),
        (actual.ty, expected.ty),
    ] {
        assert!((a - e).abs() < 0.001, "{label}: {actual:?} != {expected:?}");
    }
}

#[test]
fn each_style_poses_the_cue_at_start_middle_end_and_rests_exactly_after() {
    let (project, id) = project();
    let mut cache = AnnotationCache::default();
    let normal = layers(&project, ms(100), 1.0, &mut cache);
    assert_eq!(normal.len(), 2);
    let height = project
        .timeline
        .captions
        .cue(id)
        .unwrap()
        .annotation(project.settings.canvas)
        .size[1];
    for style in CaptionMotionStyle::ALL {
        let mut moving = project.clone();
        // A 400 ms entrance and the same exit over the last 400 ms of the cue.
        moving.timeline.captions.cue_mut(id).unwrap().motion =
            Some(CaptionMotion::new(style, ms(1000), ms(400), true));
        for (at, progress) in [
            (100, 0.0),
            (300, 0.5),
            (500, 1.0),
            (600, 1.0),
            (900, 0.5),
            (1099, 0.0025),
        ] {
            let label = format!("{style:?} at {at} ms");
            let frame = layers(&moving, ms(at), 1.0, &mut cache);
            assert_eq!(frame.len(), 2, "{label}");
            let pose = style.pose(progress);
            close(
                frame[0].transform,
                posed(normal[0].transform, height, pose.scale, pose.lift),
                &label,
            );
            assert!((frame[0].opacity - pose.opacity).abs() < 1e-6, "{label}");
            // The stack never moves: the neighbour keeps its slot and look.
            assert_eq!(frame[1].transform, normal[1].transform, "{label}");
            assert_eq!(frame[1].opacity, normal[1].opacity, "{label}");
            // Motion is a layer transform; the text is not rasterized again.
            assert_eq!(serial(&frame[0]), serial(&normal[0]), "{label}");
            assert_eq!(serial(&frame[1]), serial(&normal[1]), "{label}");
            if progress == 1.0 {
                assert_eq!(frame[0].transform, normal[0].transform, "{label}");
                assert_eq!(frame[0].opacity, normal[0].opacity, "{label}");
            }
        }
        let start = layers(&moving, ms(100), 1.0, &mut cache);
        let middle = layers(&moving, ms(300), 1.0, &mut cache);
        let rest = normal[0].transform;
        match style {
            CaptionMotionStyle::Pop => {
                assert_eq!((start[0].transform.a, start[0].transform.d), (0.0, 0.0));
                assert!(middle[0].transform.a > rest.a, "overshoot");
            }
            CaptionMotionStyle::Grow => {
                assert_eq!((start[0].transform.a, start[0].transform.d), (0.0, 0.0));
                assert!(middle[0].transform.a > 0.0 && middle[0].transform.a < rest.a);
            }
            CaptionMotionStyle::Bounce => {
                assert_eq!(start[0].opacity, 0.0);
                assert!((start[0].transform.ty - (rest.ty - height)).abs() < 0.001);
                assert!(middle[0].transform.ty < rest.ty, "still above its slot");
            }
            CaptionMotionStyle::Rise => {
                assert_eq!(start[0].opacity, 0.0);
                assert!((start[0].transform.ty - (rest.ty + height / 2.0)).abs() < 0.001);
                assert!(middle[0].transform.ty > rest.ty, "still below its slot");
                assert!((middle[0].opacity - 0.5).abs() < 1e-6);
            }
        }
        for frame in [&start, &middle] {
            assert_eq!(
                (frame[0].transform.b, frame[0].transform.c),
                (0.0, 0.0),
                "no rotation"
            );
        }
    }
}

#[test]
fn motion_multiplies_fade_and_combines_with_slide_in() {
    let (mut project, id) = project();
    let cue = project.timeline.captions.cue_mut(id).unwrap();
    cue.fade = Some(CaptionFade::preset(ms(1000)));
    cue.motion = Some(CaptionMotion::new(
        CaptionMotionStyle::Rise,
        ms(1000),
        ms(400),
        false,
    ));
    let mut cache = AnnotationCache::default();
    // 50 ms: fade 0.25 and Rise progress 0.125.
    let frame = layers(&project, ms(150), 1.0, &mut cache);
    let expected = 0.25 * CaptionMotionStyle::Rise.pose(0.125).opacity;
    assert!((frame[0].opacity - expected).abs() < 1e-6);
    // After both edges the cue is fully opaque at rest.
    let rest = layers(&project, ms(600), 1.0, &mut cache);
    assert_eq!(rest[0].opacity, 1.0);

    let plain = layers(&self::project().0, ms(600), 1.0, &mut cache);
    project.timeline.captions.cue_mut(id).unwrap().slide_in =
        Some(ct_model::captions::CaptionSlideIn::preset(ms(1000)));
    let both = layers(&project, ms(200), 1.0, &mut cache);
    // Slide In moves only horizontally, Rise only vertically.
    assert!(both[0].transform.tx < plain[0].transform.tx);
    assert!(both[0].transform.ty > plain[0].transform.ty);
    assert_eq!(both[1].transform, plain[1].transform);
}

#[test]
fn grouped_cues_use_the_same_pose_on_their_source_clock() {
    let (mut child, id) = project();
    child.timeline.captions.cues.retain(|cue| cue.id == id);
    child.timeline.captions.cue_mut(id).unwrap().motion = Some(CaptionMotion::new(
        CaptionMotionStyle::Bounce,
        ms(1000),
        ms(400),
        true,
    ));
    let mut outer = child.clone();
    outer.timeline = Project::default().timeline;
    // The group shows child time 0..1100 ms from 2000 ms on.
    outer
        .timeline
        .insert_clip(
            0,
            Clip::new(
                ms(2000),
                ms(1100),
                ClipSource::Group(Box::new(Group::new(child.timeline.clone()))),
                Time::ZERO,
                Some(ms(1100)),
            ),
        )
        .unwrap();
    outer.timeline.validate().unwrap();
    assert_eq!(outer.required_version(), 47);
    let mut cache = SceneCache::new();
    let mut annotations = AnnotationCache::default();
    for child_at in [100, 250, 300, 500, 900] {
        let scene = build_scene(&outer, ms(2000 + child_at), 1.0, &mut cache, |_| None);
        assert_eq!(scene.layers.len(), 1);
        let LayerContent::Composition(inner) = &scene.layers[0].content else {
            panic!("group composition")
        };
        assert_eq!(inner.layers.len(), 1);
        let direct = layers(&child, ms(child_at), 1.0, &mut annotations);
        close(
            inner.layers[0].transform,
            direct[0].transform,
            &format!("group at {child_at} ms"),
        );
        assert!((inner.layers[0].opacity - direct[0].opacity).abs() < 1e-6);
    }
}

#[test]
fn subtitles_stay_static_and_the_export_notice_reports_motion() {
    let (mut project, id) = project();
    let plain = project.clone();
    project.timeline.captions.cue_mut(id).unwrap().motion =
        Some(CaptionMotion::preset(CaptionMotionStyle::Pop, ms(1000)));
    let range = (ms(100), ms(1100));
    assert!(captions::static_output_omits_animation(&project, range));
    assert!(!captions::static_output_omits_animation(&plain, range));
    for codec in [
        SubtitleCodec::Srt,
        SubtitleCodec::MovText,
        SubtitleCodec::Ass,
    ] {
        let moving = captions::subtitle_track(&project, range, codec);
        let still = captions::subtitle_track(&plain, range, codec);
        assert_eq!(moving.header, still.header);
        let text = |track: &ct_media::SubtitleTrack| {
            track
                .cues
                .iter()
                .map(|cue| (cue.start, cue.end, cue.text.clone()))
                .collect::<Vec<_>>()
        };
        assert_eq!(text(&moving), text(&still));
    }
}

#[test]
fn burn_in_frames_match_the_preview_scene_and_equal_static_output_after_the_entrance() {
    let (plain, id) = project();
    let mut project = plain.clone();
    project.timeline.captions.cue_mut(id).unwrap().motion = Some(CaptionMotion::new(
        CaptionMotionStyle::Pop,
        ms(1000),
        ms(400),
        false,
    ));
    let gpu = ct_render::headless_device().unwrap();
    let size = project.settings.canvas;
    let preview = |project: &Project, at: Time| {
        let scene = build_scene(project, at, 1.0, &mut SceneCache::new(), |_| None);
        let target = RenderTarget::new(&gpu.device, size);
        let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
        compositor.render(&scene, &target);
        target.read_rgba(&gpu.device, &gpu.queue)
    };
    let frame = |project: &Project, at: Time| {
        ct_engine::export::render_frame(project, at, size, Some(&gpu)).unwrap()
    };
    let middle = frame(&project, ms(300));
    assert_eq!(middle, preview(&project, ms(300)), "burn-in equals preview");
    assert_ne!(middle, frame(&plain, ms(300)), "the entrance is visible");
    assert_eq!(
        frame(&project, ms(600)),
        frame(&plain, ms(600)),
        "after the entrance the frame is exactly the static caption"
    );
}
