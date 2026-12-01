use super::*;
use crate::{MediaId, Speed};

fn s(value: f64) -> Time {
    Time::from_seconds(value)
}

fn video(start: Time, duration: Time) -> Clip {
    Clip::new(
        start,
        duration,
        ClipSource::Media {
            media: MediaId(1),
            video_stream: Some(0),
            audio_stream: None,
        },
        Time::ZERO,
        Some(s(30.0)),
    )
}

#[test]
fn shortening_a_hold_keeps_markers_on_the_surviving_static_source() {
    let mut timeline = Timeline::with_tracks(2);
    let mut held = video(Time::ZERO, s(6.0));
    held.speed = Speed::STILL;
    let held = timeline.insert_clip(0, held).unwrap();
    let annotation = timeline
        .insert_clip(
            1,
            Clip::new(s(4.0), s(6.0), ClipSource::Color([0; 4]), Time::ZERO, None),
        )
        .unwrap();
    timeline
        .add_clip_marker(annotation, s(5.0), "Trimmed")
        .unwrap();
    timeline
        .add_clip_marker(annotation, s(8.0), "Kept")
        .unwrap();

    timeline.set_still_length(held, s(2.0)).unwrap();

    let points = timeline.resolved_markers();
    assert_eq!(points.len(), 1);
    assert_eq!((points[0].time, points[0].label.as_str()), (s(4.0), "Kept"));
    let clip = timeline.clip(annotation).unwrap();
    assert_eq!(clip.start, s(2.0));
    assert_eq!(clip.source_in, s(2.0));
    assert_eq!(
        clip.markers.len(),
        2,
        "trimmed metadata remains recoverable"
    );
    timeline.validate().unwrap();
}

#[test]
fn a_magnetic_static_prefix_keeps_markers_with_the_shifted_content() {
    let mut timeline = Timeline::with_tracks(2);
    timeline.insert_clip(0, video(Time::ZERO, s(10.0))).unwrap();
    timeline.insert_clip(1, video(Time::ZERO, s(2.0))).unwrap();
    let annotation = timeline
        .insert_clip(
            1,
            Clip::new(s(2.0), s(6.0), ClipSource::Color([0; 4]), Time::ZERO, None),
        )
        .unwrap();
    timeline.set_magnetic(1, true).unwrap();
    timeline
        .add_clip_marker(annotation, s(5.0), "Follow")
        .unwrap();
    let original = timeline.clone();

    let held = timeline.freeze_frame(s(2.0), s(2.0)).unwrap()[0];

    assert_eq!(timeline.resolved_markers()[0].time, s(7.0));
    let clip = timeline.clip(annotation).unwrap();
    assert_eq!(clip.start, s(2.0));
    assert_eq!(clip.duration, s(8.0));
    assert_eq!(clip.source_in, s(-2.0));
    timeline.validate().unwrap();
    for length in [s(0.5), s(3.0)] {
        let mut changed = timeline.clone();
        changed.set_still_length(held, length).unwrap();
        let mut direct = original.clone();
        direct.freeze_frame(s(2.0), length).unwrap();
        assert_eq!(changed, direct, "resizing keeps the source clock canonical");
    }
}
