use super::*;
use crate::automation::protocol::{Edit, EditResult};
use ct_model::{Clip, ClipSource, Group, Time, TrackId};
use serde_json::json;

#[test]
fn track_flag_wire_requires_a_canonical_id_and_the_exact_boolean() {
    for (value, expected) in [
        (
            json!({"edit":"set_track_muted","track":"18446744073709551615","muted":true}),
            Edit::SetTrackMuted {
                track: U64(u64::MAX),
                muted: true,
            },
        ),
        (
            json!({"edit":"set_track_hidden","track":"0","hidden":false}),
            Edit::SetTrackHidden {
                track: U64(0),
                hidden: false,
            },
        ),
    ] {
        assert_eq!(
            serde_json::from_value::<Edit>(value.clone()).unwrap(),
            expected
        );
        assert_eq!(serde_json::to_value(&expected).unwrap(), value);
    }
    for invalid in [
        json!({"edit":"set_track_muted","track":"1"}),
        json!({"edit":"set_track_muted","track":"1","muted":null}),
        json!({"edit":"set_track_muted","track":"1","muted":0}),
        json!({"edit":"set_track_muted","track":"1","muted":"false"}),
        json!({"edit":"set_track_muted","track":1,"muted":false}),
        json!({"edit":"set_track_muted","track":"01","muted":false}),
        json!({"edit":"set_track_muted","track":"-1","muted":false}),
        json!({"edit":"set_track_muted","track":"1","muted":false,"hidden":false}),
        json!({"edit":"set_track_hidden","track":"1"}),
        json!({"edit":"set_track_hidden","track":"1","hidden":"true"}),
        json!({"edit":"set_track_hidden","track_index":"0","hidden":true}),
        json!({"edit":"set_track_hidden","track":"1","hidden":false,"locked":false}),
    ] {
        assert!(serde_json::from_value::<Edit>(invalid).is_err());
    }
    for result in [
        EditResult::SetTrackMuted {
            track: U64(u64::MAX),
        },
        EditResult::SetTrackHidden { track: U64(0) },
    ] {
        let value = serde_json::to_value(&result).unwrap();
        assert_eq!(serde_json::from_value::<EditResult>(value).unwrap(), result);
    }
}

#[test]
fn track_flags_use_unique_local_id_and_refuse_locked_even_when_equal() {
    let mut timeline = Timeline::with_tracks(2);
    let id = U64(9_007_199_254_740_993);
    timeline.tracks[0].id = TrackId(id.0);
    timeline.tracks[1].id = TrackId(7);
    let mut child = Timeline::with_tracks(1);
    child.tracks[0].id = TrackId(777);
    child
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(1000),
                ClipSource::Color([10, 20, 30, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(1000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_millis(1000)),
            ),
        )
        .unwrap();
    let original = timeline.clone();
    assert!(matches!(
        set_muted(&mut timeline, U64(0), true),
        Err(EditError::NotFound)
    ));
    assert!(matches!(
        set_hidden(&mut timeline, U64(777), true),
        Err(EditError::NotFound)
    ));
    assert_eq!(timeline, original);
    set_muted(&mut timeline, id, true).unwrap();
    set_hidden(&mut timeline, U64(7), true).unwrap();
    let mut expected = original;
    expected.tracks[0].muted = true;
    expected.tracks[1].hidden = true;
    assert_eq!(timeline, expected);
    set_muted(&mut timeline, id, true).unwrap();
    set_hidden(&mut timeline, U64(7), true).unwrap();
    assert_eq!(timeline, expected);

    timeline.tracks[0].locked = true;
    let locked = timeline.clone();
    assert!(matches!(
        set_muted(&mut timeline, id, true),
        Err(EditError::Locked)
    ));
    assert!(matches!(
        set_hidden(&mut timeline, id, false),
        Err(EditError::Locked)
    ));
    assert_eq!(timeline, locked);
    timeline.tracks[1].id = TrackId(id.0);
    let duplicated = timeline.clone();
    assert!(matches!(
        set_muted(&mut timeline, id, false),
        Err(EditError::UnsupportedGroup(_))
    ));
    assert_eq!(timeline, duplicated);
}
