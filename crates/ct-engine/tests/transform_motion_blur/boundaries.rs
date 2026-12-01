//! Additive literal edge cases; uses only fixture helpers, never the production sampler.
use super::*;
use ct_engine::composition::scale_scene;
use ct_model::camera::{CameraView, CompositionCamera};
use ct_model::matte::{Matte, MatteMode, MatteSource};
use ct_model::timeline::Edge;
use ct_model::transition::{Transition, TransitionKind};

#[test]
fn singular_center_scale_does_not_discard_eight_visible_exposure_neighbors() {
    let (mut p, id) = direct();
    let c = clip_mut(&mut p, id);
    c.transform.position = Animatable::constant([0.0; 2]);
    for tenth in 0..=10 {
        c.transform.scale.set_at(
            ms(tenth * 100),
            if tenth == 5 { 0.0 } else { 1.0 / 24.0 },
            true,
        );
    }
    for key in &mut c.transform.scale.keyframes {
        key.easing = Easing::Hold;
    }
    let result = scene(&p, ms(2500));
    assert_eq!(
        at(&pixels(&result), 96, 48),
        [227, 0, 0, 227],
        "eight visible samples keep the singular ninth's zero weight"
    );
    assert_eq!(exposure_count(&result), 1);
    assert_eq!(
        hit_test(&p, ms(2500), [96.0, 48.0]),
        None,
        "center scale stays singular for editing"
    );
}

#[test]
fn source_outside_canvas_at_center_still_enters_through_eight_exposure_samples() {
    let (mut p, id) = direct();
    let c = clip_mut(&mut p, id);
    c.transform.position = Animatable::constant([0.0; 2]);
    for tenth in 0..=10 {
        c.transform.position.set_at(
            ms(tenth * 100),
            if tenth == 5 { [124.0, 0.0] } else { [0.0; 2] },
            true,
        );
    }
    for key in &mut c.transform.position.keyframes {
        key.easing = Easing::Hold;
    }
    let result = scene(&p, ms(2500));
    assert_eq!(
        at(&pixels(&result), 96, 48),
        [227, 0, 0, 227],
        "neutral source must not be clipped to its offscreen center placement"
    );
    assert_eq!(hit_test(&p, ms(2500), [96.0, 48.0]), None);
}

#[test]
fn own_crop_and_opacity_are_center_values_for_every_spatial_sample() {
    let (mut p, id) = direct();
    let c = clip_mut(&mut p, id);
    c.transform.crop.set_at(Time::ZERO, [0.0; 4], true);
    c.transform
        .crop
        .set_at(ms(1000), [0.8, 0.0, 0.0, 0.0], true);
    for key in &mut c.transform.crop.keyframes {
        key.easing = Easing::Linear;
    }
    c.transform.opacity.value = 0.5;
    let rendered = pixels(&scene(&p, ms(2500)));
    for center in CENTERS {
        assert_eq!(
            at(&rendered, center - 3, 48),
            [0; 4],
            "same center crop hides each sample's left edge"
        );
        assert_eq!(
            at(&rendered, center + 2, 48),
            [14, 0, 0, 14],
            "right half keeps center opacity, x={center}"
        );
    }
    // Spatial neighbors cannot resurrect a picture whose CENTER opacity is zero.
    let c = clip_mut(&mut p, id);
    c.transform.opacity.set_at(Time::ZERO, 1.0, true);
    c.transform.opacity.set_at(ms(500), 0.0, true);
    c.transform.opacity.set_at(ms(600), 1.0, true);
    for key in &mut c.transform.opacity.keyframes {
        key.easing = Easing::Hold;
    }
    assert!(pixels(&scene(&p, ms(2500))).iter().all(|value| *value == 0));
}

#[test]
fn transition_only_visibility_outside_own_span_keeps_the_original_picture_exactly() {
    let (mut p, id) = direct();
    let next = Clip::new(
        ms(3000),
        ms(1000),
        ClipSource::Color([0, 0, 255, 255]),
        Time::ZERO,
        None,
    );
    p.timeline.insert_clip(0, next).unwrap();
    p.timeline
        .set_transition(
            id,
            Edge::End,
            Some(Transition {
                kind: TransitionKind::Fade,
                duration: ms(400),
                easing: Some(Easing::Linear),
            }),
        )
        .unwrap();
    let mut old = p.clone();
    clip_mut(&mut old, id).effects.motion_blur = None;
    let expected = pixels(&scene(&old, ms(3100)));
    assert!(
        at(&expected, 176, 48)[0] > 0,
        "outgoing transition picture really contributes after own end"
    );
    assert!(
        at(&expected, 10, 48)[2] > 0,
        "incoming picture really contributes"
    );
    let result = scene(&p, ms(3100));
    assert_eq!(
        exposure_count(&result),
        0,
        "no active exposure after the clip's half-open end"
    );
    assert_eq!(pixels(&result), expected);
}

#[test]
fn canvas_matte_clips_the_averaged_trails_without_becoming_the_moving_picture() {
    let (mut p, id) = direct();
    let matte_track = p.timeline.tracks[1].id;
    let mut matte = Clip::new(
        ms(2000),
        ms(1000),
        ClipSource::Color([255; 4]),
        Time::ZERO,
        None,
    );
    matte.transform.scale.value = 0.5;
    matte.transform.position.value = [-48.0, 0.0];
    p.timeline.insert_clip(1, matte).unwrap();
    p.timeline.tracks[1].hidden = true;
    clip_mut(&mut p, id).effects.matte = Some(Matte {
        source: MatteSource::Track(matte_track),
        mode: MatteMode::Alpha,
    });
    let rendered = pixels(&scene(&p, ms(2500)));
    // The mask is x=[0,96), y=[24,72). Sampling a pre-masked center picture
    // would wrongly carry its cut with all nine transforms.
    for center in [32, 48, 64, 80] {
        assert_eq!(
            at(&rendered, center + 1, 48),
            [28, 0, 0, 28],
            "full earlier trail passes stationary mask"
        );
    }
    for center in [96, 112, 128, 144, 160] {
        assert_eq!(
            at(&rendered, center + 1, 48),
            [0; 4],
            "later trail clipped by stationary mask"
        );
    }
}

fn assert_retained_caps(scene: &Scene, cap: u32) -> usize {
    fn visit(layers: &[ct_render::Layer], cap: u32) -> usize {
        let mut found = 0;
        for layer in layers {
            match &layer.content {
                LayerContent::Exposure(exposure) => {
                    found += 1;
                    assert_eq!(
                        exposure.max_dimension, cap,
                        "retained scene keeps the admitted device cap"
                    );
                    assert!(
                        exposure.size.into_iter().all(|v| v > 0 && v <= cap),
                        "output {:?}",
                        exposure.size
                    );
                    assert!(
                        exposure.source.size.into_iter().all(|v| v > 0 && v <= cap),
                        "source {:?}",
                        exposure.source.size
                    );
                    found += visit(&exposure.source.layers, cap);
                }
                LayerContent::Composition(inner) => found += visit(&inner.layers, cap),
                _ => {}
            }
            if let Some(matte) = &layer.matte {
                found += visit(&matte.layers, cap);
                if let Some(backdrop) = &matte.backdrop {
                    found += visit(&backdrop.layers, cap);
                }
            }
        }
        found
    }
    visit(&scene.layers, cap)
}

#[test]
fn admitted_exposure_caps_survive_cache_drop_output_scaling_and_camera_enlargement() {
    const CAP: u32 = 32;
    let (mut p, _) = direct();
    for camera in [false, true] {
        p.timeline.camera = camera.then(|| CompositionCamera {
            view: Animatable::constant(CameraView {
                center: [0.5; 2],
                extent: 0.05,
            }),
        });
        let mut cache = SceneCache::new();
        cache.set_max_texture_dimension(CAP);
        let original = build_scene(&p, ms(2500), 1.0, &mut cache, |_| None);
        assert!(
            assert_retained_caps(&original, CAP) > 0,
            "fixture must contain exposure"
        );
        drop(cache);
        let scaled = scale_scene(original, [768, 384]);
        assert!(assert_retained_caps(&scaled, CAP) > 0);
        assert!(
            pixels(&scaled).iter().any(|value| *value > 0),
            "bounded scene still renders content"
        );
    }
}

fn assert_inner_composition_caps(scene: &Scene, cap: u32, inside_exposure: bool) -> usize {
    let mut compositions = 0;
    for layer in &scene.layers {
        match &layer.content {
            LayerContent::Exposure(exposure) => {
                assert_eq!(exposure.max_dimension, cap);
                assert!(
                    exposure
                        .size
                        .into_iter()
                        .all(|size| size > 0 && size <= cap)
                );
                assert!(
                    exposure
                        .source
                        .size
                        .into_iter()
                        .all(|size| size > 0 && size <= cap)
                );
                compositions += assert_inner_composition_caps(&exposure.source, cap, true);
            }
            LayerContent::Composition(child) => {
                if inside_exposure {
                    compositions += 1;
                    assert!(
                        child.size.into_iter().all(|size| size > 0 && size <= cap),
                        "nested composition inside admitted exposure exceeds {cap}: {:?}",
                        child.size
                    );
                }
                compositions += assert_inner_composition_caps(child, cap, inside_exposure);
            }
            _ => {}
        }
    }
    compositions
}

#[test]
fn blurred_group_admission_also_bounds_complete_nested_composition_rasters() {
    const CAP: u32 = 32;
    let mut leaf = Timeline::with_tracks(1);
    leaf.insert_clip(
        0,
        Clip::new(
            Time::ZERO,
            ms(1000),
            ClipSource::Color([255, 0, 0, 255]),
            Time::ZERO,
            None,
        ),
    )
    .unwrap();
    let mut middle = Timeline::with_tracks(1);
    middle
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(1000),
                ClipSource::Group(Box::new(Group::new(leaf))),
                Time::ZERO,
                Some(ms(1000)),
            ),
        )
        .unwrap();
    let mut p = project();
    let mut moving_group = moving(2000);
    moving_group.source = ClipSource::Group(Box::new(Group::new(middle)));
    moving_group.source_len = Some(ms(1000));
    p.timeline.insert_clip(0, moving_group).unwrap();
    p.timeline.validate().unwrap();
    for camera in [false, true] {
        p.timeline.camera = camera.then(|| CompositionCamera {
            view: Animatable::constant(CameraView {
                center: [0.5; 2],
                extent: 0.05,
            }),
        });
        let mut cache = SceneCache::new();
        cache.set_max_texture_dimension(CAP);
        let original = build_scene(&p, ms(2500), 1.0, &mut cache, |_| None);
        assert!(
            assert_inner_composition_caps(&original, CAP, false) >= 2,
            "two actual inner Group composition rasters required"
        );
        drop(cache);
        let scaled = scale_scene(original, [768, 384]);
        assert!(assert_inner_composition_caps(&scaled, CAP, false) >= 2);
        assert!(pixels(&scaled).iter().any(|value| *value > 0));
    }
}
