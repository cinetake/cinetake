use super::*;
use ct_model::annotation::{Shadow, ShapeKind};
use ct_model::{Annotation, Time};

const COLOR: [u8; 4] = [240, 40, 80, 255];

fn annotation() -> Annotation {
    let mut annotation = Annotation::audio_level_bars();
    annotation.size = [100.0, 60.0];
    annotation.style.fill = Some(COLOR);
    annotation
}

fn pixel(raster: &Raster, scale: f32, x: f32, y: f32) -> [u8; 4] {
    raster.pixel(
        ((x + raster.margin) * scale) as u32,
        ((y + raster.margin) * scale) as u32,
    )
}

#[test]
fn exact_decibel_levels_have_finite_clamped_heights() {
    for (value, expected) in [
        (0.0, 0.0),
        (0.0001, 0.0),
        (0.001, 0.0),
        (0.01, 1.0 / 3.0),
        (0.1, 2.0 / 3.0),
        (1.0, 1.0),
        (2.0, 1.0),
        (-1.0, 0.0),
        (f32::NAN, 0.0),
        (f32::INFINITY, 0.0),
        (f32::NEG_INFINITY, 0.0),
    ] {
        let result = audio_level_heights([value, 0.0]);
        assert!(
            (result[0] - expected).abs() < 1e-6,
            "peak {value}: {result:?}"
        );
        assert_eq!(result[1], 0.0);
        assert!(result.into_iter().all(f32::is_finite));
    }
}

#[test]
fn stereo_channels_grow_from_the_bottom_with_an_empty_gap() {
    for scale in [1.0, 2.0] {
        let raster =
            rasterize_at_with_levels(&annotation(), scale, Time::ZERO, Some([1.0, 0.01])).unwrap();
        assert_eq!(pixel(&raster, scale, 20.0, 1.0), COLOR, "left is 0 dBFS");
        assert_eq!(pixel(&raster, scale, 20.0, 58.0), COLOR);
        assert_eq!(
            pixel(&raster, scale, 75.0, 38.0)[3],
            0,
            "right is only 20 of 60 pixels high"
        );
        assert_eq!(pixel(&raster, scale, 75.0, 42.0), COLOR);
        assert_eq!(pixel(&raster, scale, 75.0, 58.0), COLOR);
        assert_eq!(pixel(&raster, scale, 50.0, 50.0)[3], 0, "10% gap");
        assert_eq!(raster.pixel(0, 0)[3], 0, "transparent margin");
    }
}

#[test]
fn unknown_levels_are_distinct_from_known_silence_and_clip_local_time() {
    let annotation = annotation();
    assert!(rasterize(&annotation, 1.0).is_none());
    assert!(rasterize_at(&annotation, 1.0, Time::ZERO).is_none());
    assert!(rasterize_at_with_levels(&annotation, 1.0, Time::ZERO, None).is_none());
    let silence = rasterize_at_with_levels(&annotation, 1.0, Time::ZERO, Some([0.0, 0.0])).unwrap();
    assert!(silence.rgba.iter().all(|byte| *byte == 0));
    let initial = rasterize_at_with_levels(&annotation, 1.0, Time::ZERO, Some([0.1, 1.0])).unwrap();
    let later = rasterize_at_with_levels(
        &annotation,
        1.0,
        Time::from_seconds(123.0),
        Some([0.1, 1.0]),
    )
    .unwrap();
    assert_eq!(
        initial.rgba, later.rgba,
        "outer levels, not local animation time"
    );
    assert!(
        initial.rgba != silence.rgba,
        "audible levels differ from silence"
    );
}

#[test]
fn bars_keep_premultiplication_shadow_and_raster_bounds() {
    let mut annotation = annotation();
    annotation.style.fill = Some([200, 100, 50, 128]);
    let half = rasterize_at_with_levels(&annotation, 1.0, Time::ZERO, Some([1.0, 1.0])).unwrap();
    assert_eq!(pixel(&half, 1.0, 20.0, 20.0), [100, 50, 25, 128]);
    annotation.style.fill = Some(COLOR);
    annotation.style.shadow = Some(Shadow {
        color: [0, 0, 0, 255],
        offset: [4.0, 4.0],
        blur: 0.0,
    });
    let shadow = rasterize_at_with_levels(&annotation, 1.0, Time::ZERO, Some([1.0, 0.0])).unwrap();
    assert_eq!(pixel(&shadow, 1.0, 47.0, 25.0), [0, 0, 0, 255]);
    annotation.style.shadow = None;
    annotation.size = [16_384.0, 2.0];
    let bounded = rasterize_at_with_levels(&annotation, 2.0, Time::ZERO, Some([1.0, 1.0])).unwrap();
    assert!(bounded.width <= MAX_EDGE as u32 && bounded.height <= MAX_EDGE as u32);
    for size in [[0.0, 60.0], [f32::NAN, 60.0], [100.0, f32::INFINITY]] {
        annotation.size = size;
        assert!(rasterize_at_with_levels(&annotation, 1.0, Time::ZERO, Some([1.0, 1.0])).is_none());
    }
}

#[test]
fn ordinary_annotations_ignore_unrelated_level_input() {
    let annotation = Annotation::shape(ShapeKind::Rectangle, COLOR);
    let old = rasterize_at(&annotation, 0.5, Time::ZERO).unwrap();
    let runtime =
        rasterize_at_with_levels(&annotation, 0.5, Time::ZERO, Some([0.01, 1.0])).unwrap();
    assert_eq!(old.rgba, runtime.rgba);
}
