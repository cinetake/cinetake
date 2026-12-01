use super::*;
use crate::automation::protocol::Inspection;
use ct_model::{Clip, ClipSource, Marker, MarkerId, Time, Track, TrackId};
use serde_json::json;

fn raw_clip(start: i64, duration: i64) -> Clip {
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(1),
        ClipSource::Color([1, 2, 3, 255]),
        Time::ZERO,
        None,
    );
    clip.start = Time(start);
    clip.duration = Time(duration);
    clip
}

fn literal(timeline: &Timeline, expected: i64) {
    let before = timeline.clone();
    assert_eq!(
        inspect(timeline),
        TimelineEndInfo::Known {
            time: I64(expected)
        }
    );
    // Only representable evaluated LAST sums reach this existing model helper.
    assert_eq!(timeline.end(), Time(expected));
    assert_eq!(timeline, &before);
}

#[test]
fn timeline_end_wire_and_checked_literals_preserve_last_clip_negative_caption_and_bounds() {
    let legacy = json!({
        "document":{"token":"inspection-end-fixture","instance":"1","epoch":"0","revision":"0","focus":[]},
        "name":"fixture","dirty":false,"canvas":[128,32],"clip_count":"0","marker_count":"0",
        "clips":[],"markers":[],"next_clip_offset":null,"next_marker_offset":null,
        "selected_clips":[],"selection_truncated":false,"scope_locked":false,"busy":false,
        "can_undo":false,"can_redo":false
    });
    let old: Inspection = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(old.timeline_end, None);
    assert_eq!(serde_json::to_value(old).unwrap(), legacy);
    for end in [
        TimelineEndInfo::Known {
            time: I64(i64::MAX),
        },
        TimelineEndInfo::Known { time: I64(-7) },
        TimelineEndInfo::Invalid {},
    ] {
        let wire = serde_json::to_value(end).unwrap();
        assert_eq!(
            serde_json::from_value::<TimelineEndInfo>(wire).unwrap(),
            end
        );
    }
    assert_eq!(
        serde_json::to_value(TimelineEndInfo::Known {
            time: I64(i64::MAX)
        })
        .unwrap(),
        json!({"state":"known","time":"9223372036854775807"})
    );
    for bad in [
        json!({"state":"known"}),
        json!({"state":"known","time":0}),
        json!({"state":"known","time":"-0"}),
        json!({"state":"known","time":"01"}),
        json!({"state":"known","time":"1","extra":true}),
        json!({"state":"invalid","time":"0"}),
    ] {
        assert!(serde_json::from_value::<TimelineEndInfo>(bad).is_err());
    }
    let mut empty = Timeline::with_tracks(0);
    literal(&empty, 0);
    empty
        .captions
        .add(Time::ZERO, Time::from_millis(1), "caption".into());
    empty.captions.cues[0].end = Time(13);
    literal(&empty, 13);

    let mut timeline = Timeline::with_tracks(2);
    timeline.tracks[0].clips = vec![raw_clip(1000, 100), raw_clip(-12, 3)];
    timeline.tracks[1].clips = vec![raw_clip(-20, 1)];
    timeline
        .captions
        .add(Time::ZERO, Time::from_millis(1), "raw saved caption".into());
    timeline.captions.cues[0].end = Time(-7);
    timeline.markers.push(Marker {
        id: MarkerId(90),
        time: Time(i64::MAX),
        label: "ignored marker".into(),
    });
    literal(&timeline, -7);
    timeline.captions.cues[0].end = Time(-99);
    literal(&timeline, -9);
    timeline.tracks.push(Track::new(TrackId(3)));
    literal(&timeline, 0);
    timeline.tracks[0].clips[1] = raw_clip(i64::MAX - 5, 5);
    literal(&timeline, i64::MAX);
    timeline.tracks[1].clips[0] = raw_clip(i64::MIN, -1);
    let underflow = timeline.clone();
    assert_eq!(
        inspect(&timeline),
        TimelineEndInfo::Invalid {},
        "even a non-winning last sum must be representable"
    );
    assert_eq!(timeline, underflow);
    timeline.tracks[1].clips[0] = raw_clip(-20, 1);
    timeline.tracks[0].clips[1] = raw_clip(i64::MAX, 1);
    let overflow = timeline.clone();
    assert_eq!(inspect(&timeline), TimelineEndInfo::Invalid {});
    assert_eq!(timeline, overflow);
    // Nonlast clips are deliberately not evaluated by the existing end helper.
    timeline.tracks[0].clips[0] = raw_clip(i64::MAX, 1);
    timeline.tracks[0].clips[1] = raw_clip(12, 3);
    literal(&timeline, 15);
}
