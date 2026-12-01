use super::*;
use ct_model::{FrameRate, MediaId, MediaInfo, MediaItem, media::VideoStreamInfo};
use std::path::PathBuf;
fn fixture() -> (Project, ClipId) {
    let mut project = Project::default();
    project.settings.frame_rate = FrameRate::new(10, 1);
    project.media.push(MediaItem {
        id: MediaId(7),
        path: PathBuf::from("unopened-range-speed.bin"),
        name: "Declared metadata only".into(),
        cursor: None,
        info: MediaInfo {
            duration: Time::from_millis(8000),
            container: "declared".into(),
            file_size: 0,
            is_still_image: false,
            audio: vec![],
            video: vec![VideoStreamInfo {
                index: 3,
                width: 32,
                height: 24,
                frame_rate: Some(FrameRate::FPS_60),
                codec: "declared".into(),
                pixel_format: "declared".into(),
                rotation: 0,
                bit_rate: None,
                title: None,
            }],
        },
        provenance: None,
    });
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Media {
            media: MediaId(7),
            video_stream: Some(3),
            audio_stream: None,
        },
        Time::from_millis(1000),
        Some(Time::from_millis(8000)),
    );
    clip.transform.position.set_at(Time::ZERO, [0.0, 0.0], true);
    clip.transform
        .position
        .set_at(Time::from_millis(2000), [100.0, 0.0], true);
    let id = project.timeline.insert_clip(0, clip).unwrap();
    project
        .timeline
        .insert_clip(
            1,
            Clip::new(
                Time::ZERO,
                Time::from_millis(4000),
                ClipSource::Color([10, 20, 30, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project.timeline.captions.add(
        Time::from_millis(500),
        Time::from_millis(1500),
        "manual cue".into(),
    );
    project
        .timeline
        .add_marker(Time::from_millis(1000), "marker");
    (project, id)
}
#[test]
fn range_speed_matches_normal_exact_material_and_refuses_crossing_quantization_or_id_loss() {
    let (original, id) = fixture();
    let start = Time::ZERO;
    let end = Time::from_millis(2000);
    let mut expected = original.clone();
    let normal = expected
        .timeline
        .speed_range(
            start,
            end,
            Speed::from_ppm(2_000_000),
            Some(original.settings.frame_rate),
            None,
        )
        .unwrap();
    let mut actual = original.clone();
    assert_eq!(change(&mut actual, start, end, 2_000_000).unwrap(), normal);
    assert_eq!(normal, (Time::ZERO, Time::from_millis(1000)));
    assert_eq!(actual, expected);
    let clip = actual.timeline.clip(id).unwrap();
    assert_eq!(
        (
            clip.duration,
            clip.speed.ppm(),
            clip.source_in,
            source_end(clip).unwrap()
        ),
        (
            Time::from_millis(1000),
            2_000_000,
            Time::from_millis(1000),
            Time::from_millis(3000).ticks()
        )
    );
    assert_eq!(actual.timeline.markers[0].time, Time::from_millis(500));
    assert_eq!(
        actual.timeline.captions.cues[0].start,
        Time::from_millis(250)
    );
    assert_eq!(actual.timeline.captions.cues[0].end, Time::from_millis(750));
    let mut actual = original.clone();
    assert_eq!(
        change(
            &mut actual,
            Time::from_millis(550),
            Time::from_millis(850),
            1_000_000
        )
        .unwrap(),
        (Time::from_millis(550), Time::from_millis(850))
    );
    assert_eq!(
        actual, original,
        "guarded1x does not resnap or split crossing media"
    );
    for (start, end, factor) in [
        (Time::from_millis(500), Time::from_millis(1500), 2_000_000),
        (Time::ZERO, Time::from_millis(2000), 3_000_000),
        (Time::ZERO, Time::from_millis(5000), 2_000_000),
    ] {
        let mut actual = original.clone();
        assert!(change(&mut actual, start, end, factor).is_err());
        assert_eq!(actual, original);
    }
    let mut actual = original.clone();
    actual.timeline.tracks[1].locked = true;
    let before = actual.clone();
    assert_eq!(
        change(&mut actual, start, end, 1_000_000).unwrap_err(),
        EditError::Locked
    );
    assert_eq!(actual, before);
    let mut actual = original.clone();
    actual.timeline.add_track(2);
    actual
        .timeline
        .insert_clip(
            2,
            Clip::new(
                Time::from_millis(100),
                Time::from_millis(1),
                ClipSource::Color([1, 2, 3, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let before = actual.clone();
    assert!(change(&mut actual, start, end, 10_000_000).is_err());
    assert_eq!(
        actual, before,
        "normal deletion of a short static clip is outside this API domain"
    );
}
