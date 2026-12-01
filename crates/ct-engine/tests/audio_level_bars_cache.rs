use ct_engine::annotations::AnnotationCache;
use ct_model::{Annotation, ClipId, Time};

#[test]
fn levels_change_image_content_and_serial_but_equal_normalized_heights_reuse() {
    let mut cache = AnnotationCache::new();
    let mut annotation = Annotation::audio_level_bars();
    annotation.size = [100.0, 60.0];
    let mut image =
        |levels| cache.image_at_with_levels(ClipId(1), &annotation, 1.0, Time::ZERO, levels);
    let (left, _) = image(Some([1.0, 0.01])).unwrap();
    let (same, _) = image(Some([1.0, 0.01])).unwrap();
    assert_eq!(left.serial, same.serial);
    let (right, _) = image(Some([0.01, 1.0])).unwrap();
    assert_ne!(left.serial, right.serial);
    assert_ne!(left.rgba, right.rgba);
    assert!(
        image(None).is_none(),
        "Pending must not return the last Ready image"
    );
    let (ready_again, _) = image(Some([0.01, 1.0])).unwrap();
    assert_eq!(ready_again.serial, right.serial);
    let (clipped, _) = image(Some([2.0, 10.0])).unwrap();
    let (full, _) = image(Some([1.0, 1.0])).unwrap();
    assert_eq!(
        clipped.serial, full.serial,
        "equal rendered heights share an image"
    );
    let (silence, _) = image(Some([0.0, 0.0])).unwrap();
    assert!(silence.rgba.iter().all(|byte| *byte == 0));
    assert_ne!(silence.serial, full.serial);
    assert_eq!(
        cache.len(),
        1,
        "one current image per clip, not one per timestamp"
    );
}

#[test]
fn old_annotation_cache_ignores_runtime_levels_and_legacy_wrapper_still_works() {
    let mut cache = AnnotationCache::new();
    let annotation = Annotation::text("Signal");
    let (old, _) = cache
        .image_at(ClipId(4), &annotation, 1.0, Time::ZERO)
        .unwrap();
    let (levels, _) = cache
        .image_at_with_levels(ClipId(4), &annotation, 1.0, Time::ZERO, Some([1.0, 0.0]))
        .unwrap();
    assert_eq!(old.serial, levels.serial);
    assert_eq!(old.rgba, levels.rgba);
    assert!(
        cache
            .image_at(ClipId(8), &Annotation::audio_level_bars(), 1.0, Time::ZERO)
            .is_none()
    );
}
