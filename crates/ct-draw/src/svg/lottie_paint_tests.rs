use super::*;
use ct_model::{Clip, ClipSource, FrameRate, Speed, Time};
use serde_json::json;
use std::sync::Arc;

fn artwork() -> LottieArtwork {
    let source = json!({"v":"5.12.2","w":32,"h":24,"ip":0,"op":60,"fr":30,"layers":[{
        "ty":4,"ip":0,"op":60,"ks":{},"shapes":[
            {"ty":"rc","p":{"a":0,"k":[16,12]},"s":{"a":0,"k":[16,16]},"r":{"a":0,"k":0}},
            {"ty":"st","c":{"a":1,"k":[{"t":0,"s":[0,0,1],"h":1},{"t":30,"s":[1,1,0]}]},"o":{"a":0,"k":100},"w":{"a":0,"k":4}},
            {"ty":"fl","c":{"a":1,"k":[{"t":0,"s":[1,0,0],"o":{"x":0,"y":0},"i":{"x":1,"y":1}},{"t":30,"s":[0,1,0]}]},"o":{"a":0,"k":50}}
        ]
    }]});
    crate::lottie_import::parse_lottie(
        "Animated solid paints",
        &serde_json::to_vec(&source).unwrap(),
    )
    .unwrap()
}

#[test]
fn literal_animated_fill_stroke_alpha_and_override_reset_reach_the_raster() {
    let mut art = artwork();
    for (frame, fill, stroke) in [
        (0, [128, 0, 0, 128], [0, 0, 255, 255]),
        (15, [64, 64, 0, 128], [0, 0, 255, 255]),
        (30, [0, 128, 0, 128], [255, 255, 0, 255]),
    ] {
        let raster = rasterize_lottie(&art, frame, [32, 24]).unwrap();
        assert_eq!(raster.pixel(16, 12), fill);
        assert_eq!(raster.pixel(8, 12), stroke);
    }
    let tracks = art.layers[0].paint_tracks.clone();
    art.layers[0].shapes[0]
        .fill
        .as_mut()
        .unwrap()
        .paint
        .override_color = Some([10, 20, 30, 255]);
    for frame in [0, 15, 30] {
        assert_eq!(
            rasterize_lottie(&art, frame, [32, 24])
                .unwrap()
                .pixel(16, 12),
            [5, 10, 15, 128]
        );
    }
    art.layers[0].shapes[0]
        .fill
        .as_mut()
        .unwrap()
        .paint
        .override_color = None;
    assert_eq!(
        rasterize_lottie(&art, 30, [32, 24]).unwrap().pixel(16, 12),
        [0, 128, 0, 128]
    );
    assert_eq!(art.layers[0].paint_tracks, tracks);
}

#[test]
fn trim_and_two_times_speed_use_the_existing_absolute_source_frame_grid() {
    let mut art = artwork();
    art.frame_rate = FrameRate::new(5, 2);
    art.in_frame = 10;
    art.out_frame = 15;
    art.layers[0].in_frame = 10.0;
    art.layers[0].out_frame = 15.0;
    for track in &mut art.layers[0].paint_tracks {
        let ct_model::lottie::LottieTrack::Keyframes(keys) = &mut track.color else {
            panic!()
        };
        keys[0].frame = 10.0;
        keys[1].frame = 14.0;
    }
    art.layers[0].shapes[0].fill.as_mut().unwrap().paint.opacity = 1.0;
    let mut clip = Clip::new(
        Time::from_millis(1000),
        Time::from_millis(800),
        ClipSource::Lottie(Arc::new(art.clone())),
        Time::from_millis(400),
        Some(Time::from_millis(2000)),
    );
    clip.speed = Speed::from_factor(2.0);
    for (timeline, expected_frame, expected_rgb) in [
        (Time::from_millis(1000), 11, [191, 64, 0, 255]),
        (Time::from_millis(1200) - Time(1), 11, [191, 64, 0, 255]),
        (Time::from_millis(1200), 12, [128, 128, 0, 255]),
    ] {
        let frame = art.frame_at(clip.source_time(timeline)).unwrap();
        assert_eq!(frame, expected_frame);
        assert_eq!(
            rasterize_lottie(&art, frame, [32, 24])
                .unwrap()
                .pixel(16, 12),
            expected_rgb
        );
    }
}
