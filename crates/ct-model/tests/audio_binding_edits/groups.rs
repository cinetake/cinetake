use super::*;

#[test]
fn grouping_and_extracting_only_the_visualizer_unbinds_its_external_source() {
    for extract in [false, true] {
        let (mut timeline, _, view) = pair();
        let before = timeline.clone();
        if extract {
            let extracted = timeline.extract_composition(&[view]).unwrap();
            assert_eq!(source(&extracted.timeline, view), Source::Unbound);
            extracted.timeline.validate().unwrap();
            assert_eq!(timeline, before);
        } else {
            let wrapper = timeline.group_clips(&[view]).unwrap();
            assert_eq!(source(child(&timeline, wrapper), view), Source::Unbound);
            timeline.validate().unwrap();
        }
    }
}

#[test]
fn selected_source_subset_keeps_local_identity_and_parent_observer_keeps_original_track() {
    let (mut timeline, audio, view) = pair();
    let target = timeline.tracks[0].id;
    color(&mut timeline, 0, 3, 1);
    let observer = visual(&mut timeline, 2, Source::TrackPreMaster(target), 3);
    let before = timeline.clone();
    let extracted = timeline.extract_composition(&[audio, view]).unwrap();
    assert_eq!(
        source(&extracted.timeline, view),
        Source::TrackPreMaster(target)
    );
    assert_eq!(extracted.timeline.tracks[0].clips.len(), 1);
    assert_eq!(timeline, before);

    let wrapper = timeline.group_clips(&[audio, view]).unwrap();
    let inside = child(&timeline, wrapper);
    assert_eq!(source(inside, view), Source::TrackPreMaster(target));
    assert_eq!(inside.tracks[0].clips.len(), 1);
    assert_eq!(source(&timeline, observer), Source::TrackPreMaster(target));
    let parent_source = timeline
        .tracks
        .iter()
        .find(|track| track.id == target)
        .unwrap();
    assert_eq!(parent_source.clips.len(), 1);
    assert_eq!(parent_source.clips[0].start, s(3));
    timeline.validate().unwrap();
}

#[test]
fn ungroup_remaps_children_without_rebinding_parent_observer_to_flattened_content() {
    let (inside, _, _) = pair();
    let mut parent = Timeline::with_tracks(2);
    let wrapper_track = parent.tracks[0].id;
    let wrapper = parent
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                s(1),
                ClipSource::Group(Box::new(Group::new(inside))),
                Time::ZERO,
                Some(s(1)),
            ),
        )
        .unwrap();
    let observer = visual(&mut parent, 1, Source::TrackPreMaster(wrapper_track), 0);
    let ids = parent.ungroup_clip(wrapper).unwrap();
    assert_eq!(ids.len(), 2);
    let new_source = parent.tracks[parent.find(ids[0]).unwrap().track].id;
    assert_eq!(source(&parent, ids[1]), Source::TrackPreMaster(new_source));
    assert_ne!(new_source, wrapper_track);
    assert_eq!(
        source(&parent, observer),
        Source::TrackPreMaster(wrapper_track)
    );
    assert!(
        parent
            .tracks
            .iter()
            .find(|track| track.id == wrapper_track)
            .unwrap()
            .clips
            .is_empty()
    );
    parent.validate().unwrap();
}

#[test]
fn moving_visualizer_within_the_same_timeline_preserves_source_identity() {
    let (mut timeline, _, view) = pair();
    let expected = source(&timeline, view);
    timeline.move_clips(&[view], s(2), 1).unwrap();
    assert_eq!(timeline.find(view).unwrap().track, 2);
    assert_eq!(source(&timeline, view), expected);
    assert_eq!(timeline.clip(view).unwrap().start, s(2));
    timeline.validate().unwrap();
}
