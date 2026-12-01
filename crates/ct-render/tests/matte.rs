use ct_render::{
    Affine2, Compositor, Layer, LayerContent, LayerMatte, MatteMode, RenderTarget, Scene,
    headless_device,
};

#[test]
fn alpha_and_luma_mattes_include_transparency_and_inversion() {
    let gpu = headless_device().unwrap();
    let mut renderer = Compositor::new(&gpu.device, &gpu.queue);
    let target = RenderTarget::new(&gpu.device, [8, 8]);
    let full = Affine2::rect([4.0, 4.0], [8.0, 8.0], 0.0);
    for (mode, expected) in [
        (MatteMode::Alpha, 128),
        (MatteMode::AlphaInverted, 127),
        (MatteMode::Luma, 27),
        (MatteMode::LumaInverted, 228),
    ] {
        let mut layer = Layer::new(LayerContent::Solid([1.0, 1.0, 1.0, 1.0]), full);
        layer.matte = Some(Box::new(LayerMatte {
            backdrop: None,
            layers: vec![Layer::new(LayerContent::Solid([1.0, 0.0, 0.0, 0.5]), full)],
            mode,
        }));
        renderer.render(
            &Scene {
                size: [8, 8],
                background: [0.0; 4],
                layers: vec![layer],
            },
            &target,
        );
        let rgba = target.read_rgba(&gpu.device, &gpu.queue);
        for channel in &rgba[4 * 36..4 * 37] {
            assert!(
                (i32::from(*channel) - expected).abs() <= 2,
                "{mode:?}: {rgba:?}"
            );
        }
    }
}

#[test]
fn matte_is_in_canvas_space_and_missing_source_is_transparent() {
    let gpu = headless_device().unwrap();
    let mut renderer = Compositor::new(&gpu.device, &gpu.queue);
    let target = RenderTarget::new(&gpu.device, [8, 8]);
    let full = Affine2::rect([4.0, 4.0], [8.0, 8.0], 0.0);
    let half = Affine2::rect([2.0, 4.0], [4.0, 8.0], 0.0);
    let mut layer = Layer::new(LayerContent::Solid([1.0; 4]), full);
    layer.matte = Some(Box::new(LayerMatte {
        backdrop: None,
        layers: vec![Layer::new(LayerContent::Solid([1.0; 4]), half)],
        mode: MatteMode::Alpha,
    }));
    let mut scene = Scene {
        size: [8, 8],
        background: [0.0; 4],
        layers: vec![layer],
    };
    renderer.render(&scene, &target);
    let rgba = target.read_rgba(&gpu.device, &gpu.queue);
    assert_eq!(rgba[4 * 33 + 3], 255);
    assert_eq!(rgba[4 * 38 + 3], 0);
    scene.layers[0].matte.as_mut().unwrap().layers.clear();
    renderer.render(&scene, &target);
    assert!(
        target
            .read_rgba(&gpu.device, &gpu.queue)
            .iter()
            .all(|v| *v == 0)
    );
}
