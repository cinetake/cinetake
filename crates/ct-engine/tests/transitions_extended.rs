//! Pixel references for complete-picture transitions and a real lossless encode.
use ct_engine::{composition::build_scene, scene_cache::SceneCache};
use ct_model::{
    Clip, ClipSource, Edge, FrameRate, Project, Time,
    animation::Easing,
    transition::{Direction, Transition, TransitionKind},
};
use ct_render::{Compositor, RenderTarget};
use std::sync::atomic::AtomicBool;

const SIZE: [u32; 2] = [96, 64];
struct VideoArtifacts(Vec<std::path::PathBuf>);
impl Drop for VideoArtifacts {
    fn drop(&mut self) {
        for path in &self.0 {
            let _ = std::fs::remove_file(path);
        }
    }
}
fn seconds(value: f64) -> Time {
    Time::from_seconds(value)
}
fn clip(start: f64, color: [u8; 4]) -> Clip {
    Clip::new(
        seconds(start),
        seconds(2.0),
        ClipSource::Color(color),
        Time::ZERO,
        None,
    )
}
fn transition(kind: TransitionKind) -> Transition {
    Transition {
        kind,
        duration: seconds(2.0),
        easing: Some(Easing::Linear),
    }
}
fn project(kind: TransitionKind) -> Project {
    let mut project = Project::default();
    project.settings.canvas = SIZE;
    project.settings.background = [12, 24, 36, 255];
    let a = project
        .timeline
        .insert_clip(0, clip(0.0, [220, 40, 40, 255]))
        .unwrap();
    project
        .timeline
        .insert_clip(0, clip(2.0, [40, 80, 220, 255]))
        .unwrap();
    project
        .timeline
        .set_transition(a, Edge::End, Some(transition(kind)))
        .unwrap();
    project
}
fn draw(
    project: &Project,
    time: Time,
    gpu: &ct_render::GpuContext,
    compositor: &mut Compositor,
) -> Vec<u8> {
    let scene = build_scene(project, time, 1.0, &mut SceneCache::new(), |_| None);
    let target = RenderTarget::new(&gpu.device, SIZE);
    compositor.render(&scene, &target);
    target.read_rgba(&gpu.device, &gpu.queue)
}
fn pixel(frame: &[u8], x: usize, y: usize) -> &[u8] {
    &frame[(y * SIZE[0] as usize + x) * 4..(y * SIZE[0] as usize + x) * 4 + 4]
}

#[test]
fn selecting_a_transition_face_follows_the_visible_picture() {
    for (kind, outgoing, incoming) in [
        (TransitionKind::Iris, [4.0, 4.0], [48.0, 32.0]),
        (
            TransitionKind::Cube(Direction::Left),
            [12.0, 32.0],
            [80.0, 32.0],
        ),
        (
            TransitionKind::PageFlip(Direction::Left),
            [12.0, 32.0],
            [90.0, 32.0],
        ),
    ] {
        let project = project(kind);
        let ids = project.timeline.tracks[0]
            .clips
            .iter()
            .map(|clip| clip.id)
            .collect::<Vec<_>>();
        assert_eq!(
            ct_engine::composition::hit_test(&project, seconds(2.0), outgoing),
            Some(ids[0]),
            "outgoing face {kind:?}"
        );
        assert_eq!(
            ct_engine::composition::hit_test(&project, seconds(2.0), incoming),
            Some(ids[1]),
            "incoming face {kind:?}"
        );
    }
}

#[test]
fn all_directions_have_exact_endpoints_and_distinct_intermediate_pictures() {
    let gpu = ct_render::headless_device().unwrap();
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
    for kind in [
        TransitionKind::Iris,
        TransitionKind::Blur,
        TransitionKind::Cube(Direction::Left),
        TransitionKind::PageFlip(Direction::Left),
    ] {
        for direction in Direction::ALL {
            let project = project(kind.with_direction(direction));
            let before = draw(&project, seconds(0.5), &gpu, &mut compositor);
            let start = draw(&project, seconds(1.0), &gpu, &mut compositor);
            let end = draw(&project, seconds(3.0), &gpu, &mut compositor);
            let after = draw(&project, seconds(3.5), &gpu, &mut compositor);
            assert_eq!(start, before, "start {kind:?} {direction:?}");
            assert_eq!(end, after, "end {kind:?} {direction:?}");
            let mut previous = start;
            for at in [1.25, 1.5, 2.0, 2.5, 2.75] {
                let frame = draw(&project, seconds(at), &gpu, &mut compositor);
                assert_ne!(frame, previous, "progress {kind:?} {direction:?} {at}");
                assert!(frame.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255));
                previous = frame;
            }
        }
    }
}

#[test]
fn iris_is_circular_and_blur_preserves_transparent_edges_without_sharp_leakage() {
    let gpu = ct_render::headless_device().unwrap();
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
    let iris = project(TransitionKind::Iris);
    let frame = draw(&iris, seconds(2.0), &gpu, &mut compositor);
    assert_eq!(pixel(&frame, 48, 32), &[40, 80, 220, 255]);
    assert_eq!(pixel(&frame, 0, 0), &[220, 40, 40, 255]);
    // Equal pixel distances from the centre agree despite a non-square canvas.
    assert_eq!(pixel(&frame, 73, 32), pixel(&frame, 48, 57));

    let mut blur = Project::default();
    blur.settings.canvas = SIZE;
    blur.settings.background = [0, 0, 0, 255];
    let mut white = clip(0.0, [255; 4]);
    white.transform.crop.value = [0.0, 0.0, 0.5, 0.0];
    let id = blur.timeline.insert_clip(0, white).unwrap();
    blur.timeline
        .set_transition(id, Edge::Start, Some(transition(TransitionKind::Blur)))
        .unwrap();
    let frame = draw(&blur, seconds(1.0), &gpu, &mut compositor);
    let near = pixel(&frame, 47, 32)[0];
    let beyond = pixel(&frame, 49, 32)[0];
    assert!(
        near > beyond && beyond > 0,
        "blur crosses alpha edge: {near}/{beyond}"
    );
    assert!(
        near < 125,
        "sharp image must not remain underneath blur: {near}"
    );
    assert_eq!(pixel(&frame, 80, 32), &[0, 0, 0, 255]);
}

#[test]
fn translucent_cropped_pairs_do_not_jump_at_either_boundary() {
    let gpu = ct_render::headless_device().unwrap();
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
    for kind in [
        TransitionKind::Iris,
        TransitionKind::Blur,
        TransitionKind::Cube(Direction::Left),
        TransitionKind::PageFlip(Direction::Left),
    ] {
        let mut project = project(kind);
        let clips = &mut project.timeline.tracks[0].clips;
        clips[0].transform.opacity.value = 0.4;
        clips[0].transform.crop.value = [0.0, 0.0, 0.3, 0.0];
        clips[1].transform.opacity.value = 0.6;
        clips[1].transform.crop.value = [0.3, 0.0, 0.0, 0.0];
        for (before, after) in [(0.9999, 1.0001), (2.9999, 3.0001)] {
            let a = draw(&project, seconds(before), &gpu, &mut compositor);
            let b = draw(&project, seconds(after), &gpu, &mut compositor);
            let error = a
                .iter()
                .zip(&b)
                .map(|(a, b)| f64::from(a.abs_diff(*b)))
                .sum::<f64>()
                / a.len() as f64;
            assert!(
                error < 1.0,
                "RGBA discontinuity {kind:?} at {before}: {error}"
            );
        }
    }
}

#[test]
fn track_matte_moves_with_its_picture_and_frame_stays_inside_iris() {
    use ct_model::matte::{Matte, MatteMode, MatteSource};
    let gpu = ct_render::headless_device().unwrap();
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
    let mut project = Project::default();
    project.settings.canvas = SIZE;
    project.settings.background = [12, 24, 36, 255];
    let mut mask = clip(0.0, [255; 4]);
    mask.transform.crop.value = [0.0, 0.0, 0.5, 0.0];
    project.timeline.insert_clip(1, mask).unwrap();
    project.timeline.tracks[1].hidden = true;
    let mut picture = clip(0.0, [220, 40, 40, 255]);
    picture.effects.matte = Some(Matte {
        source: MatteSource::Track(project.timeline.tracks[1].id),
        mode: MatteMode::Alpha,
    });
    let id = project.timeline.insert_clip(0, picture).unwrap();
    project
        .timeline
        .set_transition(
            id,
            Edge::End,
            Some(transition(TransitionKind::Cube(Direction::Left))),
        )
        .unwrap();
    let frame = draw(&project, seconds(1.0), &gpu, &mut compositor);
    assert!(pixel(&frame, 12, 32)[0] > 150);
    assert_eq!(
        pixel(&frame, 36, 32),
        &[12, 24, 36, 255],
        "matte must compress with source, not remain a static half-canvas mask"
    );

    let clip = &mut project.timeline.tracks[0].clips[0];
    clip.effects.matte = None;
    clip.effects.device_frame = Some(Default::default());
    clip.transform.scale.value = 0.4;
    project
        .timeline
        .set_transition(id, Edge::End, Some(transition(TransitionKind::Iris)))
        .unwrap();
    let frame = draw(&project, seconds(1.5), &gpu, &mut compositor);
    assert!(pixel(&frame, 48, 32)[0] > 150);
    for y in 0..64 {
        for x in 0..96 {
            if (x as f32 - 48.0).hypot(y as f32 - 32.0) > 16.0 {
                assert_eq!(
                    pixel(&frame, x, y),
                    &[12, 24, 36, 255],
                    "frame escaped iris at {x},{y}"
                );
            }
        }
    }
}

#[test]
fn folding_a_region_effect_keeps_the_lower_track_stationary() {
    let gpu = ct_render::headless_device().unwrap();
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
    let mut project = Project::default();
    project.settings.canvas = SIZE;
    project
        .timeline
        .insert_clip(0, clip(0.0, [160, 160, 160, 255]))
        .unwrap();
    let mut annotation = ct_model::Annotation::effect(ct_model::annotation::EffectKind::Highlight);
    annotation.size = [32.0, 24.0];
    let effect = Clip::new(
        Time::ZERO,
        seconds(2.0),
        ClipSource::Annotation(Box::new(annotation)),
        Time::ZERO,
        None,
    );
    let id = project.timeline.insert_clip(1, effect).unwrap();
    project
        .timeline
        .set_transition(
            id,
            Edge::End,
            Some(transition(TransitionKind::Cube(Direction::Left))),
        )
        .unwrap();
    let frame = draw(&project, seconds(1.0), &gpu, &mut compositor);
    assert_ne!(
        pixel(&frame, 24, 32),
        &[160, 160, 160, 255],
        "effect follows folding source picture"
    );
    for x in [4, 8, 40, 60, 90] {
        assert_eq!(
            pixel(&frame, x, 32),
            &[160, 160, 160, 255],
            "unrelated backdrop at {x} was warped or shaded"
        );
    }
}

#[test]
fn feathered_region_transition_has_no_second_feather_at_its_start() {
    let gpu = ct_render::headless_device().unwrap();
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
    let mut project = Project::default();
    project.settings.canvas = SIZE;
    project
        .timeline
        .insert_clip(0, clip(0.0, [160, 160, 160, 255]))
        .unwrap();
    let mut annotation = ct_model::Annotation::effect(ct_model::annotation::EffectKind::Highlight);
    annotation.size = [32.0, 24.0];
    let ct_model::annotation::AnnotationKind::Effect(effect) = &mut annotation.kind else {
        unreachable!();
    };
    effect.feather = 8.0;
    let id = project
        .timeline
        .insert_clip(
            1,
            Clip::new(
                Time::ZERO,
                seconds(2.0),
                ClipSource::Annotation(Box::new(annotation)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let mut transition = transition(TransitionKind::Cube(Direction::Left));
    transition.duration = seconds(1.0);
    project
        .timeline
        .set_transition(id, Edge::End, Some(transition))
        .unwrap();
    let a = draw(&project, seconds(0.9999), &gpu, &mut compositor);
    let b = draw(&project, seconds(1.0001), &gpu, &mut compositor);
    let difference = a.iter().zip(&b).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
    assert!(
        difference <= 2,
        "already-rendered feather was multiplied again: max pixel difference {difference}"
    );
}

#[test]
fn each_transition_matches_preview_pixels_in_an_actual_encoded_video() {
    use ct_engine::export::{ExportJob, ExportKind, export};
    let gpu = ct_render::headless_device().unwrap();
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
    let mut combined = Project::default();
    combined.settings.canvas = SIZE;
    combined.settings.background = [12, 24, 36, 255];
    for (index, kind) in [
        TransitionKind::Iris,
        TransitionKind::Blur,
        TransitionKind::Cube(Direction::Up),
        TransitionKind::PageFlip(Direction::Right),
    ]
    .into_iter()
    .enumerate()
    {
        let offset = index as f64 * 4.0;
        let mut outgoing = clip(offset, [220, 40, 40, 255]);
        outgoing.transform.crop.value = [0.08, 0.05, 0.12, 0.1];
        outgoing.transform.rotation.value = 8.0;
        let a = combined.timeline.insert_clip(0, outgoing).unwrap();
        combined
            .timeline
            .insert_clip(0, clip(offset + 2.0, [40, 80, 220, 255]))
            .unwrap();
        combined
            .timeline
            .set_transition(a, Edge::End, Some(transition(kind)))
            .unwrap();
    }
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("transition-export");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("four-kinds-{}.mkv", std::process::id()));
    let reference_path = dir.join(format!("four-kinds-reference-{}.mkv", std::process::id()));
    let artifacts = VideoArtifacts(vec![path.clone(), reference_path.clone()]);
    let job = ExportJob {
        path: path.clone(),
        range: (Time::ZERO, seconds(16.0)),
        size: SIZE,
        frame_rate: FrameRate::new(4, 1),
        mux: ct_media::MuxOptions {
            container: ct_media::Container::Matroska,
            fast_start: false,
        },
        fit: Default::default(),
        captions: Default::default(),
        chapters: false,
        kind: ExportKind::Video {
            encoder: "ffv1".into(),
            rate: ct_media::RateControl::Quality(0),
            preset: None,
            keyframe_interval: None,
            audio: None,
            passes: Default::default(),
            software_fallback: None,
        },
        mark_synthetic: true,
    };
    // FFV1 itself is lossless, but its selected YUV format subsamples RGB chroma.
    // Feed independently composed preview frames through that same color conversion
    // and compare decoded bytes exactly, instead of loosening a pixel tolerance.
    let settings = ct_media::VideoSettings {
        encoder: "ffv1".into(),
        width: SIZE[0],
        height: SIZE[1],
        frame_rate: job.frame_rate,
        rate: ct_media::RateControl::Quality(0),
        keyframe_interval: None,
        preset: None,
    };
    let mut writer =
        ct_media::MediaWriter::create(&reference_path, Some(&settings), None, &[]).unwrap();
    for frame in 0..64 {
        let expected = draw(
            &combined,
            seconds(frame as f64 / 4.0),
            &gpu,
            &mut compositor,
        );
        writer.write_video(&expected, SIZE[0], SIZE[1]).unwrap();
    }
    writer.finish().unwrap();
    export(&combined, &job, Some(&gpu), &AtomicBool::new(false), |_| {}).unwrap();
    let mut decoder = ct_media::VideoDecoder::open(&path, None).unwrap();
    let mut reference = ct_media::VideoDecoder::open(&reference_path, None).unwrap();
    for index in 0..4 {
        for progress in [1.0, 1.25, 1.5, 2.0, 2.5, 2.75, 3.0] {
            let at = seconds(index as f64 * 4.0 + progress);
            let expected = reference.frame_at(at).unwrap().unwrap();
            let actual = decoder.frame_at(at).unwrap().unwrap();
            assert!(
                actual.rgba == expected.rgba,
                "transition {index} at {progress}: encoded preview/export pixels differ"
            );
        }
    }
    drop((decoder, reference));
    drop(artifacts);
    assert!(!path.exists() && !reference_path.exists());
}
