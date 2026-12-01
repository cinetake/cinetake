//! Selected-stream freeze geometry; generated video only, no playback devices.

#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;

#[path = "freeze_selected_stream/mod.rs"]
mod freeze_selected_stream;

use std::sync::Arc;
use std::time::{Duration, Instant};

use ct_engine::TimelinePlayer;
use ct_engine::export::ExportFrames;
use ct_media::VideoDecoder;
use ct_model::Time;

use freeze_selected_stream::fixture::Fixture;

fn native_case(first_rotation: i32, selected_rotation: i32, reverse: bool) {
    let fixture = Fixture::new();
    let (project, id) = fixture.project(first_rotation, selected_rotation, reverse);
    let selected = project.media[0].info.video_stream(1).unwrap();
    assert_eq!((selected.width, selected.height), (80, 40));
    let at = Time::from_millis(600);
    let frozen_at = Time::from_millis(200);
    let mut reference = VideoDecoder::open(&fixture.path, Some(1)).unwrap();
    let frozen = reference.frame_at(frozen_at).unwrap().unwrap();
    let live = reference.frame_at(at).unwrap().unwrap();
    assert!(frozen.pixel(10, 30)[0].abs_diff(live.pixel(10, 30)[0]) > 30);
    let mut unrelated = VideoDecoder::open(&fixture.path, Some(0)).unwrap();
    let wrong_stream = unrelated.frame_at(frozen_at).unwrap().unwrap();
    assert!(wrong_stream.pixel(10, 30)[0].abs_diff(frozen.pixel(10, 30)[0]) > 50);

    // Literal stored-space sample positions, independent of StillPatch mapping.
    let (inside, outside) = match selected_rotation {
        0 => ((10, 5), [(10, 30), (60, 10)]),
        90 => ((10, 30), [(10, 5), (60, 10)]),
        _ => unreachable!(),
    };
    let assert_picture = |rgba: &[u8], width: u32, height: u32, route: &str| {
        assert_eq!((width, height), (80, 40), "{route}: selected stream size");
        let pixel = |(x, y): (u32, u32)| {
            let offset = ((y * width + x) * 4) as usize;
            &rgba[offset..offset + 4]
        };
        assert_eq!(
            pixel(inside),
            frozen.pixel(inside.0, inside.1),
            "{route}: frozen location"
        );
        for point in outside {
            assert_eq!(
                pixel(point),
                live.pixel(point.0, point.1),
                "{route}: live location {point:?}"
            );
        }
    };
    let mut frames = ExportFrames::new((400, 400));
    let exported = frames.frame(&project, id, at).unwrap();
    assert_picture(&exported.rgba, exported.width, exported.height, "export");

    let mut player = TimelinePlayer::new(Arc::new(project), None, || {});
    player.set_max_frame_size(Some((400, 400)));
    player.seek(at);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        player.update();
        if player.frames_ready() && player.frame(id).is_some() {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "selected-stream preview timed out"
        );
        std::thread::yield_now();
    }
    let preview = player.frame(id).unwrap();
    assert_eq!(player.frame_time(id), Some(live.pts));
    assert_picture(&preview.rgba, preview.width, preview.height, "preview");
    assert!(
        preview.rgba == exported.rgba,
        "preview/export selected-stream pixels differ"
    );
    // Players/decoders close before the fixture's own temporary files are removed.
}

#[test]
fn second_video_stream_uses_its_own_rotation_in_preview_and_export() {
    native_case(0, 90, false);
}

#[test]
fn unrotated_second_video_does_not_inherit_the_first_streams_rotation() {
    native_case(90, 0, false);
}

#[test]
fn reversing_metadata_order_keeps_selected_native_stream_and_patch() {
    native_case(0, 90, true);
}
