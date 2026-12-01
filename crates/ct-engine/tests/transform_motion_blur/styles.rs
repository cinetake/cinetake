//! Center-picture style ordering, with literal independent spatial probes.
use super::*;
use ct_model::effects::{DeviceFrame, DeviceKind, DropShadow};
use ct_model::motion::CornerPin;

#[test]
fn rotated_center_picture_keeps_canvas_axis_shadow_before_exposure() {
    let (mut p, id) = direct();
    let clip = clip_mut(&mut p, id);
    clip.transform.rotation.value = 90.0;
    clip.effects.shadow = Some(DropShadow {
        color: [0, 0, 255, 255],
        offset: [0.0, 240.0],
        blur: 0.0,
    });
    let before = p.clone();
    let mut ordinary = p.clone();
    clip_mut(&mut ordinary, id).effects.motion_blur = None;
    let baseline = pixels(&scene(&ordinary, ms(2500)));
    assert_eq!(at(&baseline, 96, 48), [255, 0, 0, 255]);
    assert_eq!(
        at(&baseline, 96, 58),
        [0, 0, 255, 255],
        "ordinary canvas-axis shadow prerequisite"
    );
    let exposed = pixels(&scene(&p, ms(2500)));
    // Scale 1/24 turns a 240 px shadow offset into 10 px down. Rotation
    // changes the red picture to 4x8, but the established shadow axis stays down.
    for x in CENTERS {
        assert_eq!(at(&exposed, x, 48), [28, 0, 0, 28], "red sample at {x}");
        assert_eq!(
            at(&exposed, x, 58),
            [0, 0, 28, 28],
            "center shadow sample at {x}"
        );
    }
    assert_eq!(
        at(&exposed, 22, 48),
        [0; 4],
        "shadow must not rotate left a second time"
    );
    assert_eq!(p, before);
}

#[test]
fn animated_corner_pin_uses_only_the_center_picture_before_exposure() {
    let (mut p, id) = direct();
    let mut pin = CornerPin::default();
    for point in &mut pin.points {
        let [x, y] = point.value;
        point.set_at(Time::ZERO, [x, y], true);
        point.set_at(ms(1000), [x, y + 2.0], true);
        for key in &mut point.keyframes {
            key.easing = Easing::Linear;
        }
    }
    clip_mut(&mut p, id).transform.corner_pin = Some(pin);
    p.timeline.validate().unwrap();
    let before = p.clone();
    let mut ordinary = p.clone();
    clip_mut(&mut ordinary, id).effects.motion_blur = None;
    let baseline = pixels(&scene(&ordinary, ms(2500)));
    // At local500ms every corner has moved exactly one picture-height down.
    // The ordinary picture is 8x4, so its center moves from48 to52.
    assert_eq!(at(&baseline, 96, 52), [255, 0, 0, 255]);
    assert_eq!(at(&baseline, 96, 48), [0; 4]);
    let exposed = pixels(&scene(&p, ms(2500)));
    nine_red(&exposed, 52, 28);
    for x in CENTERS {
        assert_eq!(
            at(&exposed, x, 48),
            [0; 4],
            "unwarped row at {x} must stay empty"
        );
    }
    assert_eq!(p, before);
}

fn wide_at(bytes: &[u8], x: u32, y: u32) -> [u8; 4] {
    let offset = ((y * 1536 + x) * 4) as usize;
    bytes[offset..offset + 4].try_into().unwrap()
}

#[test]
fn real_device_frame_and_screen_fade_as_one_center_picture_before_exposure() {
    let (mut p, id) = direct();
    p.settings.canvas = [1536, 768];
    let clip = clip_mut(&mut p, id);
    clip.transform.scale.value = 1.0 / 12.0;
    clip.transform.opacity.value = 0.4;
    for key in &mut clip.transform.position.keyframes {
        key.value[0] *= 8.0;
    }
    clip.effects.device_frame = Some(DeviceFrame {
        kind: DeviceKind::Phone,
        light: true,
    });
    p.timeline.validate().unwrap();
    let before = p.clone();
    let mut ordinary = p.clone();
    clip_mut(&mut ordinary, id).effects.motion_blur = None;
    let baseline = pixels(&scene(&ordinary, ms(2500)));
    // A128x64 landscape screen is centered at768,384. Its top is352;
    // the real light phone bezel extends2.88px above it. The top middle has
    // no camera dot (landscape puts that on the left). Probe y351 is opaque
    // bezel, outside the red screen, away from the outer outline.
    let bezel = wide_at(&baseline, 768, 351);
    // Avoid the 0.5 UNORM half-tie; the ordinary 40-percent fade is exact.
    assert_eq!(
        bezel,
        [98, 98, 98, 102],
        "actual faded light bezel prerequisite"
    );
    assert_eq!(wide_at(&baseline, 768, 384), [102, 0, 0, 102]);

    let exposed_scene = scene(&p, ms(2500));
    let LayerContent::Exposure(exposure) = &exposed_scene.layers[0].content else {
        panic!("the real framed picture belongs inside one exposure")
    };
    assert_eq!(
        exposure.source.layers.len(),
        2,
        "center screen and actual frame exactly once"
    );
    assert!(
        exposure
            .source
            .layers
            .iter()
            .any(|l| matches!(&l.content, LayerContent::PremultipliedImage(_)))
    );
    assert!(
        exposure
            .source
            .layers
            .iter()
            .any(|l| matches!(&l.content, LayerContent::Solid(_)))
    );
    for layer in &exposure.source.layers {
        assert_eq!(
            layer.group,
            Some(ct_render::LayerGroup {
                id: id.0,
                opacity: 0.4
            })
        );
        assert_eq!(
            layer.opacity, 1.0,
            "the 40-percent fade applies once to the combined picture"
        );
    }
    let exposed = pixels(&exposed_scene);
    // Literal nine sample centers: own position -512,-384,...,512 plus768.
    // Each opaque 40-percent faded screen or bezel contributes round(255*0.4/9)=11.
    for x in [256, 384, 512, 640, 768, 896, 1024, 1152, 1280] {
        assert_eq!(
            wide_at(&exposed, x, 384),
            [11, 0, 0, 11],
            "screen sample at {x}"
        );
        assert_eq!(
            wide_at(&exposed, x, 351),
            [11; 4],
            "real frame sample at {x}"
        );
    }
    assert_eq!(wide_at(&exposed, 128, 351), [0; 4]);
    assert_eq!(p, before);
}
