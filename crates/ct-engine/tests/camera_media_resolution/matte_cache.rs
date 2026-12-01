use super::*;

pub(super) fn images(layers: &[ct_render::Layer], out: &mut Vec<(u32, u32, u64)>) {
    for layer in layers {
        if let ct_render::LayerContent::PremultipliedImage(image) = &layer.content {
            out.push((image.width, image.height, image.serial));
        }
        if let ct_render::LayerContent::Composition(scene) = &layer.content {
            images(&scene.layers, out);
        }
        if let Some(matte) = &layer.matte {
            images(&matte.layers, out);
        }
    }
}

#[test]
fn shared_matte_at_fixed_and_camera_resolutions_reuses_unchanged_conversions() {
    let mut fixture = fixture_sized([5120, 1280]);
    fixture.project.settings.canvas = [256, 64];
    let matte = ct_model::matte::Matte {
        source: ct_model::matte::MatteSource::Media(fixture.project.media[0].id),
        mode: ct_model::matte::MatteMode::Luma,
    };
    let first = &mut fixture.project.timeline.tracks[0].clips[0];
    first.source = ClipSource::Color([255; 4]);
    first.effects.matte = Some(matte);
    fixture.project.timeline.tracks[1].camera_exempt = true;
    let mut second = Clip::new(
        Time::ZERO,
        Time::from_seconds(1.0),
        ClipSource::Color([255; 4]),
        Time::ZERO,
        None,
    );
    second.effects.matte = Some(matte);
    fixture.project.timeline.insert_clip(1, second).unwrap();
    let mut cache = SceneCache::new();
    let scene = build_scene(&fixture.project, Time::ZERO, 1.0, &mut cache, |_| None);
    let mut before = Vec::new();
    images(&scene.layers, &mut before);
    assert_eq!(before.len(), 2);
    assert_eq!((before[0].0, before[0].1), (5120, 1280));
    assert_eq!((before[1].0, before[1].1), (4096, 1024));
    for _ in 0..4 {
        let scene = build_scene(&fixture.project, Time::ZERO, 1.0, &mut cache, |_| None);
        let mut after = Vec::new();
        images(&scene.layers, &mut after);
        assert_eq!(
            after, before,
            "same matte source/time at two active sizes must not reconvert or upload on every unchanged UI frame"
        );
    }
    fixture.project.timeline.tracks[1].hidden = true;
    let scene = build_scene(&fixture.project, Time::ZERO, 1.0, &mut cache, |_| None);
    let mut only_active = Vec::new();
    images(&scene.layers, &mut only_active);
    assert_eq!(only_active, before[..1]);
    fixture.project.timeline.tracks[1].hidden = false;
    let scene = build_scene(&fixture.project, Time::ZERO, 1.0, &mut cache, |_| None);
    let mut returned = Vec::new();
    images(&scene.layers, &mut returned);
    assert_eq!(returned[0], before[0]);
    assert_eq!((returned[1].0, returned[1].1), (before[1].0, before[1].1));
    assert_ne!(
        returned[1].2, before[1].2,
        "inactive sizes are evicted rather than retained indefinitely"
    );
}
