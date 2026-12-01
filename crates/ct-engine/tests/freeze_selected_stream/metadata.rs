use ct_engine::freeze_region::StillPatch;
use ct_model::{MediaInfo, Time, VideoStreamInfo};

use super::fixture;

fn metadata(rotation: i32, reverse: bool) -> MediaInfo {
    let stream = |index, width, height, rotation| VideoStreamInfo {
        index,
        width,
        height,
        rotation,
        frame_rate: None,
        codec: "generated".into(),
        pixel_format: "yuv444p".into(),
        bit_rate: None,
        title: None,
    };
    let mut video = vec![stream(2, 96, 64, 0), stream(7, 800, 400, rotation)];
    if reverse {
        video.reverse();
    }
    MediaInfo {
        duration: Time::from_seconds(1.0),
        container: "generated".into(),
        video,
        audio: vec![],
        file_size: 0,
        is_still_image: false,
    }
}

fn close<const N: usize>(actual: [f32; N], expected: [f32; N]) {
    assert!(
        actual
            .iter()
            .zip(expected)
            .all(|(a, b)| (*a - b).abs() < 1e-6),
        "{actual:?} != {expected:?}"
    );
}

#[test]
fn stream_index_not_vector_position_controls_rectangle_radius_and_feather() {
    for reverse in [false, true] {
        for (rotation, rect, stored) in [
            (0, [0.0, 0.0, 0.5, 0.25], [200.0, 100.0]),
            (90, [0.0, 0.5, 0.25, 1.0], [400.0, 200.0]),
            (180, [0.5, 0.75, 1.0, 1.0], [200.0, 100.0]),
            (270, [0.75, 0.0, 1.0, 0.5], [400.0, 200.0]),
        ] {
            let (mut project, id) =
                fixture::project("metadata-only".into(), metadata(rotation, reverse), Some(7));
            let location = project.timeline.find(id).unwrap();
            let clip = &mut project.timeline.tracks[location.track].clips[location.index];
            let region = clip.effects.freeze.as_mut().unwrap();
            region.radius = 10.0;
            region.feather = 5.0;
            let patch = StillPatch::of(&project, project.timeline.clip(id).unwrap()).unwrap();
            close(patch.rect, rect);
            close(patch.radius, stored.map(|n| 10.0 / n));
            close(patch.feather, stored.map(|n| 5.0 / n));
            assert_eq!(patch.frame, Time::from_millis(200));
        }
    }
}

#[test]
fn absent_selected_stream_and_no_video_selection_do_not_borrow_first_metadata() {
    for selected in [Some(99), None] {
        let (project, id) = fixture::project("metadata-only".into(), metadata(90, false), selected);
        assert_eq!(
            StillPatch::of(&project, project.timeline.clip(id).unwrap()),
            None
        );
    }
    let (mut project, id) = fixture::project("metadata-only".into(), metadata(90, false), Some(7));
    project.media[0].info.is_still_image = true;
    assert_eq!(
        StillPatch::of(&project, project.timeline.clip(id).unwrap()),
        None
    );
}
