//! The API adds no track defaults or allocation lineage of its own.
use super::*;
use crate::automation::protocol::{Edit, EditResult, U64};
use ct_model::{Clip, ClipSource, Time, Track};
use serde_json::json;

#[test]
fn add_track_is_strict_empty_edit_and_uses_ordinary_defaults_loaded_ids_and_reservations() {
    let wire = json!({"edit":"add_track"});
    let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(edit, Edit::AddTrack {});
    assert_eq!(serde_json::to_value(edit).unwrap(), wire);
    for invalid in [
        json!({"edit":"add_track","track":"1"}),
        json!({"edit":"add_track","index":0}),
        json!({"edit":"add_track","name":null}),
        json!({"edit":"add_track","clips":[]}),
    ] {
        assert!(serde_json::from_value::<Edit>(invalid).is_err());
    }
    let mut timeline = Timeline::with_tracks(2);
    timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(1000),
                ClipSource::Color([1, 2, 3, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    timeline.add_marker(Time::from_millis(500), "Retained marker");
    let pending = timeline.new_clip_id();
    assert_eq!(pending.0, 5);
    let before = timeline.clone();
    let mut ordinary = before.clone();
    let ordinary_id = ordinary.add_track(ordinary.tracks.len());
    let id = append(&mut timeline);
    assert_eq!(id.0, 6, "pending issued ID5 is not reused");
    assert_eq!(id, ordinary_id);
    assert_eq!(
        timeline, ordinary,
        "the shared model path is the entire operation"
    );
    assert_eq!(timeline.tracks.last(), Some(&Track::new(id)));
    assert_eq!(&timeline.tracks[..2], &before.tracks);
    assert_eq!(timeline.captions, before.captions);
    assert_eq!(timeline.markers, before.markers);
    assert_eq!(timeline.camera, before.camera);
    assert_eq!(
        serde_json::to_value(EditResult::AddTrack { track: U64(id.0) }).unwrap(),
        json!({"edit":"add_track","track":"6"})
    );

    // Runtime reservations deliberately do not serialize. Loaded occupied IDs
    // and a stale/MAX cursor still use the existing bounded-gap allocator.
    let mut saved = serde_json::to_value(&before).unwrap();
    saved["next_id"] = json!(u64::MAX);
    saved["tracks"][0]["id"] = json!(u64::MAX);
    let mut loaded: Timeline = serde_json::from_value(saved).unwrap();
    let original = loaded.clone();
    let wrap = append(&mut loaded);
    assert_eq!(wrap.0, 1);
    assert_eq!(loaded.tracks.last(), Some(&Track::new(wrap)));
    assert_eq!(&loaded.tracks[..2], &original.tracks);
    assert_eq!(loaded.markers, original.markers);
    assert_eq!(loaded.captions, original.captions);
    assert_eq!(loaded.camera, original.camera);
    let mut zero_counter = serde_json::to_value(&original).unwrap();
    zero_counter["next_id"] = json!(0);
    let mut loaded: Timeline = serde_json::from_value(zero_counter).unwrap();
    assert_eq!(append(&mut loaded).0, 1);
}
