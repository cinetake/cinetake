use super::*;
use ct_model::lottie::LottieTrack;
use ct_model::{Clip, ClipSource, FrameRate, Speed, Time};
use serde_json::json;
use std::sync::Arc;

fn artwork() -> LottieArtwork {
    let source = json!({"v":"5.12.2","w":32,"h":24,"ip":0,"op":20,"fr":10,"layers":[{
        "ty":4,"ip":0,"op":20,"ks":{"o":{"a":0,"k":50}},"shapes":[{"ty":"gr","it":[
            {"ty":"rc","p":{"a":0,"k":[16,12]},"s":{"a":0,"k":[16,16]},"r":{"a":0,"k":0}},
            {"ty":"st","c":{"a":0,"k":[0,0,1,1]},"o":{"a":1,"k":[{"t":0,"s":[100],"h":1},{"t":10,"s":[50]}]},"w":{"a":0,"k":4}},
            {"ty":"fl","c":{"a":1,"k":[{"t":0,"s":[1,0,0],"o":{"x":0,"y":0},"i":{"x":1,"y":1}},{"t":10,"s":[0,1,0]}]},"o":{"a":1,"k":[{"t":0,"s":[100],"o":{"x":0,"y":0},"i":{"x":1,"y":1}},{"t":10,"s":[0]}]}},
            {"ty":"tr","o":{"a":0,"k":50}}
        ]}]
    }]});
    crate::lottie_import::parse_lottie(
        "Animated paint opacity",
        &serde_json::to_vec(&source).unwrap(),
    )
    .unwrap()
}
fn pixel(raster: &Raster, x: u32, expected: [u8; 4]) {
    let actual = raster.pixel(x, 12);
    assert!(
        actual
            .into_iter()
            .zip(expected)
            .all(|(a, b)| a.abs_diff(b) <= 1),
        "x{x}: {actual:?}, expected {expected:?}"
    );
}

#[test]
fn animated_paint_alpha_is_applied_once_before_group_layer_and_override_rgba() {
    let mut art = artwork();
    for (frame, fill, stroke) in [
        (0, [64, 0, 0, 64], [0, 0, 64, 64]),
        (5, [16, 16, 0, 32], [0, 0, 64, 64]),
        (10, [0; 4], [0, 0, 32, 32]),
    ] {
        let raster = rasterize_lottie(&art, frame, [32, 24]).unwrap();
        pixel(&raster, 16, fill);
        pixel(&raster, 8, stroke);
    }
    let opacity = art.layers[0].paint_opacity_tracks.clone();
    art.layers[0].shapes[0]
        .fill
        .as_mut()
        .unwrap()
        .paint
        .override_color = Some([200, 0, 0, 128]);
    pixel(
        &rasterize_lottie(&art, 5, [32, 24]).unwrap(),
        16,
        [13, 0, 0, 16],
    );
    assert_eq!(art.layers[0].paint_opacity_tracks, opacity);
    art.layers[0].shapes[0]
        .fill
        .as_mut()
        .unwrap()
        .paint
        .override_color = None;
    pixel(
        &rasterize_lottie(&art, 5, [32, 24]).unwrap(),
        16,
        [16, 16, 0, 32],
    );
    // Two independently translucent children composite first. Attenuating each
    // child by group/layer opacity would leave a different overlap and alpha.
    let mut overlap = artwork();
    let layer = &mut overlap.layers[0];
    layer.paint_tracks.clear();
    layer.shapes[0].stroke = None;
    layer.paint_opacity_tracks.retain(|track| !track.stroke);
    let mut front = layer.shapes[0].clone();
    front.fill.as_mut().unwrap().paint.original = [0, 0, 255, 255];
    layer.shapes.push(front);
    let mut front_opacity = layer.paint_opacity_tracks[0].clone();
    front_opacity.shape = 1;
    layer.paint_opacity_tracks.push(front_opacity);
    layer.opacity_groups[0].end_shape = 2;
    pixel(
        &rasterize_lottie(&overlap, 5, [32, 24]).unwrap(),
        16,
        [16, 0, 32, 48],
    );

    art.layers[0].paint_opacity_tracks[0].shape = 99;
    assert!(rasterize_lottie(&art, 5, [32, 24]).is_none());
}

#[test]
fn paint_opacity_and_rgb_hold_the_same_trimmed_double_speed_source_frame() {
    let mut art = artwork();
    art.frame_rate = FrameRate::new(5, 2);
    art.in_frame = 10;
    art.out_frame = 15;
    let layer = &mut art.layers[0];
    layer.in_frame = 10.0;
    layer.out_frame = 15.0;
    layer.opacity = LottieTrack::Static(100.0);
    layer.opacity_groups.clear();
    for track in &mut layer.paint_tracks {
        let LottieTrack::Keyframes(keys) = &mut track.color else {
            panic!()
        };
        keys[0].frame = 10.0;
        keys[1].frame = 14.0;
    }
    for track in &mut layer.paint_opacity_tracks {
        let LottieTrack::Keyframes(keys) = &mut track.opacity else {
            panic!()
        };
        keys[0].frame = 10.0;
        keys[1].frame = 14.0;
    }
    let mut clip = Clip::new(
        Time::from_millis(1000),
        Time::from_millis(800),
        ClipSource::Lottie(Arc::new(art.clone())),
        Time::from_millis(400),
        Some(Time::from_millis(2000)),
    );
    clip.speed = Speed::from_factor(2.0);
    for (time, expected_frame, fill) in [
        (Time::from_millis(1000), 11, [143, 48, 0, 191]),
        (Time::from_millis(1200) - Time(1), 11, [143, 48, 0, 191]),
        (Time::from_millis(1200), 12, [64, 64, 0, 128]),
    ] {
        let frame = art.frame_at(clip.source_time(time)).unwrap();
        assert_eq!(frame, expected_frame);
        pixel(&rasterize_lottie(&art, frame, [32, 24]).unwrap(), 16, fill);
    }
}
