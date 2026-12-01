use super::*;
use crate::behavior::{Behavior, BehaviorKind, BehaviorPhase};
use crate::motion::MotionPath;

fn secs(value: f64) -> Time {
    Time::from_seconds(value)
}

#[test]
fn linked_edit_chain_maps_captions_once_and_keeps_motion_and_cursor_on_source_time() {
    let mut timeline = Timeline::with_tracks(2);
    let mut original = Clip::new(
        secs(1.0),
        secs(4.0),
        ClipSource::Media {
            media: MediaId(1),
            video_stream: Some(0),
            audio_stream: None,
        },
        secs(2.0),
        Some(secs(20.0)),
    );
    original.transform.behaviors.push(Behavior::new(
        BehaviorKind::Pulse,
        BehaviorPhase::During,
        secs(4.0),
    ));
    original.transform.motion_path =
        Some(MotionPath::new(vec![[0.0, 0.0], [80.0, 40.0]], secs(4.0)));
    original
        .cursor
        .path
        .set_point(secs(4.0), Some([0.7, 0.2]))
        .unwrap();
    let a = timeline.insert_clip(0, original.clone()).unwrap();
    let b = timeline.insert_clip(1, original.clone()).unwrap();
    timeline.link_clips(&[a, b]).unwrap();
    timeline
        .captions
        .add(secs(2.0), secs(4.0), "One mapped cue".into());

    timeline.move_clips(&[a], secs(2.0), 0).unwrap();
    assert_eq!(
        (
            timeline.captions.cues[0].start,
            timeline.captions.cues[0].end
        ),
        (secs(4.0), secs(6.0))
    );
    timeline.trim_start(a, secs(4.0)).unwrap();
    timeline
        .set_speed(&[a], Speed::from_factor(2.0), None)
        .unwrap();
    assert_eq!(timeline.captions.cues.len(), 1);
    assert_eq!(
        (
            timeline.captions.cues[0].start,
            timeline.captions.cues[0].end
        ),
        (secs(4.0), secs(5.0))
    );
    let expected = original.transform.evaluated(secs(2.0));
    for id in [a, b] {
        let clip = timeline.clip(id).unwrap();
        assert_eq!(clip.source_time(secs(4.5)), secs(4.0));
        assert_eq!(clip.cursor, original.cursor);
        let actual = clip.transform.evaluated(secs(0.5));
        assert!((actual.position[0] - expected.position[0]).abs() < 0.001);
        assert!((actual.scale - expected.scale).abs() < 0.001);
    }

    let rights = timeline.split(&[a], secs(4.5)).unwrap();
    assert_eq!(timeline.captions.cues.len(), 2);
    timeline.ripple_delete_clips(&[a]).unwrap();
    assert_eq!(timeline.captions.cues.len(), 1);
    assert_eq!(
        (
            timeline.captions.cues[0].start,
            timeline.captions.cues[0].end
        ),
        (secs(4.0), secs(4.5))
    );
    for id in rights {
        let clip = timeline.clip(id).unwrap();
        assert_eq!(clip.start, secs(4.0));
        assert_eq!(clip.source_time(clip.start), secs(4.0));
        assert_eq!(clip.cursor, original.cursor);
        let actual = clip.transform.evaluated(Time::ZERO);
        assert!((actual.position[0] - expected.position[0]).abs() < 0.001);
        assert!((actual.scale - expected.scale).abs() < 0.001);
    }
}
