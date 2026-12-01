use super::*;
use std::collections::HashSet;

fn assert_bound_locally(timeline: &Timeline) {
    assert_eq!(
        annotation(timeline, 0).audio_source,
        Source::TrackPreMaster(timeline.tracks[1].id)
    );
    timeline.validate().unwrap();
}

#[test]
fn recursive_remapping_resolves_local_maps_before_identically_numbered_children() {
    let mut timeline = bound_timeline();
    timeline.add_track(2);
    insert_group(&mut timeline, 2, bound_timeline());
    let original_target = timeline.tracks[1].id;
    assert_eq!(child(&timeline, 2).tracks[1].id, original_target);
    timeline.remap_ids();
    assert_bound_locally(&timeline);
    assert_bound_locally(child(&timeline, 2));
    assert_ne!(timeline.tracks[1].id, original_target);
    assert_ne!(child(&timeline, 2).tracks[1].id, original_target);
    assert_ne!(timeline.tracks[1].id, child(&timeline, 2).tracks[1].id);
}

#[test]
fn independently_inserted_instances_use_disjoint_ids_without_changing_default_or_unbound() {
    let mut original = bound_timeline();
    original.add_track(2);
    original.add_track(3);
    insert(&mut original, 2, Annotation::audio_waveform());
    let mut unbound = Annotation::audio_level_bars();
    unbound.audio_source = Source::Unbound;
    insert(&mut original, 3, unbound);
    let mut first = original.clone();
    let mut second = original.clone();
    let mut counter = 1000;
    first.remap_ids_from(&mut counter).unwrap();
    second.remap_ids_from(&mut counter).unwrap();
    assert_bound_locally(&first);
    assert_bound_locally(&second);
    let ids: HashSet<_> = first.tracks.iter().map(|track| track.id).collect();
    assert!(second.tracks.iter().all(|track| !ids.contains(&track.id)));
    for instance in [&first, &second] {
        assert_eq!(annotation(instance, 2).audio_source, Source::Composition);
        assert_eq!(annotation(instance, 3).audio_source, Source::Unbound);
        assert_ne!(
            annotation(instance, 0).audio_source,
            annotation(&original, 0).audio_source
        );
    }
    assert_bound_locally(&original);
}
