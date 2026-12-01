//! One compositor distinguishes profile identity and per-frame cursor uniforms.
use ct_render::custom_color::RecordedCursor;
use ct_render::{
    Affine2, Compositor, CustomColor, GpuContext, Layer, LayerContent, LayerStyle, RenderTarget,
    Scene, headless_device,
};

#[test]
fn recorded_cursor_uniforms_do_not_reuse_the_original_profile_pipeline() {
    let GpuContext { device, queue } = headless_device().unwrap();
    let mut renderer = Compositor::new(&device, &queue);
    let target = RenderTarget::new(&device, [4, 4]);
    let scene = |cursor| {
        let mut layer = Layer::new(
            LayerContent::Solid([0.2, 0.3, 0.4, 1.0]),
            Affine2::rect([2.0, 2.0], [4.0, 4.0], 0.0),
        );
        layer.style = Some(Box::new(LayerStyle {
            custom_color: Some(CustomColor {
                expression: "vec3f(cursor, cursor_available)".into(),
                parameters: [0.0; 4],
                progress: 0.0,
                cursor,
            }),
            ..Default::default()
        }));
        Scene {
            size: [4, 4],
            background: [0.0; 4],
            layers: vec![layer],
        }
    };
    for (cursor, expected) in [
        (
            RecordedCursor::sample([0.75, 0.25], true),
            [191, 64, 255, 255],
        ),
        (RecordedCursor::sample([0.0, 0.0], true), [0, 0, 255, 255]),
        (RecordedCursor::default(), [0, 0, 0, 255]),
    ] {
        renderer
            .render_checked(&scene(Some(cursor)), &target)
            .unwrap();
        assert_eq!(&target.read_rgba(&device, &queue)[..4], &expected);
    }
    assert!(
        renderer.render_checked(&scene(None), &target).is_err(),
        "original profile cannot reuse cursor ABI by expression text"
    );
    renderer
        .render_checked(
            &scene(Some(RecordedCursor::sample([1.0, 1.0], true))),
            &target,
        )
        .unwrap();
    assert_eq!(&target.read_rgba(&device, &queue)[..4], &[255; 4]);
}
