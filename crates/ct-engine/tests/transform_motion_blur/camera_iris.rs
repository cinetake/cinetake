//! Center-time Iris with a moving owning camera. The oracle counts literal disk coverage.
use super::*;
use ct_engine::export::{ExportError, render_frame};
use ct_engine::scene_cache::{MotionBlurSampleFailure, SceneSampleError};
use ct_model::{
    Edge,
    camera::{CameraView, CompositionCamera},
    matte::{Matte, MatteMode, MatteSource},
    transition::{Transition, TransitionKind},
};

fn fixture(inverted: bool) -> (Project, ClipId) {
    let mut p = project();
    let mut red = Clip::new(
        ms(if inverted { 1000 } else { 2000 }),
        ms(2000),
        ClipSource::Color([255, 0, 0, 255]),
        Time::ZERO,
        None,
    );
    red.effects.motion_blur = Some(MotionBlur {
        exposure: ms(900),
        include_camera: true,
        include_content: false,
    });
    red.effects.matte = Some(Matte {
        source: MatteSource::Track(p.timeline.tracks[1].id),
        mode: MatteMode::Alpha,
    });
    let id = p.timeline.insert_clip(0, red).unwrap();
    if inverted {
        // A transparent incoming picture isolates the departing cutout while
        // still going through the ordinary paired-transition route.
        p.timeline
            .insert_clip(
                0,
                Clip::new(
                    ms(3000),
                    ms(2000),
                    ClipSource::Color([0; 4]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
    }
    p.timeline
        .set_transition(
            id,
            if inverted { Edge::End } else { Edge::Start },
            Some(Transition {
                kind: TransitionKind::Iris,
                duration: ms(2000),
                easing: Some(Easing::Linear),
            }),
        )
        .unwrap();
    p.timeline
        .insert_clip(
            1,
            Clip::new(
                ms(1000),
                ms(4000),
                ClipSource::Color([255, 255, 255, 128]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    p.timeline.tracks[1].hidden = true;
    let mut view = Animatable::constant(CameraView {
        center: [0.5; 2],
        extent: 0.5,
    });
    for (i, x) in CENTERS.into_iter().enumerate() {
        view.set_at(
            ms(2100 + i as i64 * 100),
            CameraView {
                center: [0.5 + (96.0 - x as f32) / 384.0, 0.5],
                extent: 0.5,
            },
            true,
        );
    }
    for key in &mut view.keyframes {
        key.easing = Easing::Hold;
    }
    p.timeline.camera = Some(CompositionCamera { view });
    (p, id)
}

#[test]
fn camera_iris_samples_center_mask_and_matte_before_camera_in_both_directions() {
    let gpu = ct_render::headless_device().expect("GPU or software adapter");
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
    let target = RenderTarget::new(&gpu.device, SIZE);
    let mut cache = SceneCache::new();
    let center = ms(2500);
    for inverted in [false, true] {
        let (mut p, id) = fixture(inverted);
        let before = p.clone();
        let preview = build_scene(&p, center, 1.0, &mut cache, |_| None);
        assert!(cache.sample_error().is_none());
        assert_eq!(exposure_count(&preview), 1);
        let exposure = preview
            .layers
            .iter()
            .find_map(|layer| match &layer.content {
                LayerContent::Exposure(exposure) => Some(exposure),
                _ => None,
            })
            .unwrap();
        let [masked] = exposure.source.layers.as_slice() else {
            panic!("the exposure contains one finished center picture");
        };
        let mask = masked.style.as_ref().and_then(|style| style.mask).unwrap();
        assert!(mask.ellipse);
        assert_eq!(mask.invert, inverted);
        let LayerContent::Composition(picture) = &masked.content else {
            panic!("the Iris mask belongs to the completed picture");
        };
        assert!(picture.layers[0].matte.is_some());

        compositor.render(&preview, &target);
        let rendered = target.read_rgba(&gpu.device, &gpu.queue);
        let frame = render_frame(&p, center, SIZE, Some(&gpu)).unwrap();
        // The fixed center progress is 1/4 in both cases. At 2x the mask
        // radius is hypot(192,96)/4 = 53.6656 px. The nine disk centers at
        // y48 are x32,48,...,160. Pixel centers at x12,96,183 are covered
        // 3,7,2 times. The hidden matte yields red=alpha=128 inside each
        // disk (outside it for the departing clip). x12 is outside the
        // center disk; a center screen-fixed mask cannot make these values.
        for (x, inside) in [(12, 3), (96, 7), (183, 2)] {
            let coverage = if inverted { 9 - inside } else { inside };
            let expected = ((coverage * 128 + 4) / 9) as u8;
            for image in [&rendered, &frame] {
                let actual = at(image, x, 48);
                assert!(
                    actual
                        .into_iter()
                        .zip([expected, 0, 0, expected])
                        .all(|(a, b)| a.abs_diff(b) <= 2),
                    "inverted={inverted}, x{x}: {actual:?}, expected red/alpha {expected}"
                );
            }
        }
        assert_eq!(p, before);
        if !inverted {
            let empty = build_scene(&p, ms(2000), 1.0, &mut cache, |_| None);
            assert!(cache.sample_error().is_none());
            assert!(empty.layers.is_empty());
        }

        // Own movement would require the already masked picture to change
        // across the exposure. It must retain the visible refusal.
        let clip = clip_mut(&mut p, id);
        clip.transform.position.set_at(Time::ZERO, [0.0, 0.0], true);
        clip.transform.position.set_at(ms(2000), [24.0, 0.0], true);
        for key in &mut clip.transform.position.keyframes {
            key.easing = Easing::Linear;
        }
        let refused = build_scene(&p, center, 1.0, &mut cache, |_| None);
        assert_eq!(exposure_count(&refused), 0);
        assert!(matches!(
            cache.sample_error(),
            Some(SceneSampleError::MotionBlur(error)) if error.reason == MotionBlurSampleFailure::UnsupportedPictureTransition
        ));
        assert!(matches!(
            render_frame(&p, center, SIZE, Some(&gpu)),
            Err(ExportError::MotionBlurSample(error)) if error.reason == MotionBlurSampleFailure::UnsupportedPictureTransition
        ));
    }
}
