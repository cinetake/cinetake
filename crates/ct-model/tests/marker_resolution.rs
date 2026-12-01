//! Literal compatibility controls; uses only the pre-existing owned resolver API.

use ct_model::{Clip, ClipId, ClipSource, Group, MarkerAddress, MarkerId, Speed, Time, Timeline};

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

fn color(start: Time, duration: Time, source_in: Time) -> Clip {
    Clip::new(
        start,
        duration,
        ClipSource::Color([31, 47, 63, 255]),
        source_in,
        None,
    )
}

fn address(path: &[ClipId], clip: Option<ClipId>, id: MarkerId) -> MarkerAddress {
    MarkerAddress {
        path: path.to_vec(),
        clip,
        id,
    }
}

fn rows(timeline: &Timeline) -> Vec<(Time, String, MarkerAddress)> {
    timeline
        .resolved_markers()
        .into_iter()
        .map(|m| (m.time, m.label, m.address))
        .collect()
}

#[test]
fn tied_markers_sort_by_full_address_without_deduplicating_local_ids() {
    let mut child = Timeline::with_tracks(1);
    let child_clip = child
        .insert_clip(0, color(Time::ZERO, ms(4000), Time::ZERO))
        .unwrap();
    let child_clip_marker = child
        .add_clip_marker(child_clip, ms(1000), "Child clip")
        .unwrap();
    let child_timeline_marker = child.add_marker(ms(1000), "Child timeline");
    child.tracks[0].hidden = true;
    child.tracks[0].muted = true;
    child.tracks[0].locked = true;

    let mut root = Timeline::with_tracks(5);
    // Insertion IDs oppose traversal order on purpose.
    let first_clip = root
        .insert_clip(2, color(Time::ZERO, ms(4000), Time::ZERO))
        .unwrap();
    let second_clip = root
        .insert_clip(1, color(Time::ZERO, ms(4000), Time::ZERO))
        .unwrap();
    let first_point = root
        .add_clip_marker(first_clip, ms(2000), "First clip")
        .unwrap();
    let second_point = root
        .add_clip_marker(second_clip, ms(2000), "Second clip")
        .unwrap();
    assert_eq!(
        first_point, second_point,
        "fixture uses equal local marker IDs"
    );
    let wrapper = |child| {
        Clip::new(
            ms(1000),
            ms(3000),
            ClipSource::Group(Box::new(Group::new(child))),
            Time::ZERO,
            Some(ms(4000)),
        )
    };
    let first_group = root.insert_clip(4, wrapper(child.clone())).unwrap();
    let second_group = root.insert_clip(3, wrapper(child)).unwrap();
    let wrapper_point = root
        .add_clip_marker(first_group, ms(2000), "Wrapper")
        .unwrap();
    let root_point = root.add_marker(ms(2000), "Root");
    assert!(first_clip < second_clip && first_group < second_group);
    for track in &mut root.tracks {
        track.hidden = true;
        track.muted = true;
        track.locked = true;
    }
    root.validate().unwrap();
    let before = root.clone();

    let expected = vec![
        (ms(2000), "Root".into(), address(&[], None, root_point)),
        (
            ms(2000),
            "First clip".into(),
            address(&[], Some(first_clip), first_point),
        ),
        (
            ms(2000),
            "Second clip".into(),
            address(&[], Some(second_clip), second_point),
        ),
        (
            ms(2000),
            "Wrapper".into(),
            address(&[], Some(first_group), wrapper_point),
        ),
        (
            ms(2000),
            "Child timeline".into(),
            address(&[first_group], None, child_timeline_marker),
        ),
        (
            ms(2000),
            "Child clip".into(),
            address(&[first_group], Some(child_clip), child_clip_marker),
        ),
        (
            ms(2000),
            "Child timeline".into(),
            address(&[second_group], None, child_timeline_marker),
        ),
        (
            ms(2000),
            "Child clip".into(),
            address(&[second_group], Some(child_clip), child_clip_marker),
        ),
    ];
    assert_eq!(
        rows(&root),
        expected,
        "full-address order retains every hidden/locked namespace"
    );
    assert_eq!(root, before);
}

#[test]
fn nested_tick_rounding_and_each_half_open_window_are_preserved() {
    let mut leaf = Timeline::with_tracks(1);
    leaf.insert_clip(0, color(Time::ZERO, ms(4), Time::ZERO))
        .unwrap();
    let zero = leaf.add_marker(Time(0), "Zero");
    let one = leaf.add_marker(Time(1), "One");
    let two = leaf.add_marker(Time(2), "Two");
    let last = leaf.add_marker(Time(2_116_798), "Last visible");
    leaf.add_marker(Time(2_116_799), "Rounds to inner end");
    leaf.add_marker(ms(3), "Inner source end");

    let mut middle = Timeline::with_tracks(1);
    let mut inner = Clip::new(
        ms(1000),
        ms(2),
        ClipSource::Group(Box::new(Group::new(leaf))),
        Time::ZERO,
        Some(ms(4)),
    );
    inner.speed = Speed::from_ppm(1_500_000);
    let inner_id = middle.insert_clip(0, inner).unwrap();
    middle.add_marker(Time(705_599_999), "Before outer source window");
    middle.add_marker(ms(1002), "Outer source end");
    let mut root = Timeline::with_tracks(1);
    let mut outer = Clip::new(
        ms(3000),
        ms(4),
        ClipSource::Group(Box::new(Group::new(middle))),
        ms(1000),
        Some(ms(1002)),
    );
    outer.speed = Speed::from_ppm(500_000);
    let outer_id = root.insert_clip(0, outer).unwrap();
    root.validate().unwrap();

    // Separate ceil(2/1.5)=2, then ceil(2/0.5)=4. A flattened 0.75x
    // mapping would incorrectly give 3 ticks. Clip durations remain >= 1 ms.
    let expected = vec![
        (
            Time(2_116_800_000),
            "Zero".into(),
            address(&[outer_id, inner_id], None, zero),
        ),
        (
            Time(2_116_800_002),
            "One".into(),
            address(&[outer_id, inner_id], None, one),
        ),
        (
            Time(2_116_800_004),
            "Two".into(),
            address(&[outer_id, inner_id], None, two),
        ),
        (
            Time(2_119_622_398),
            "Last visible".into(),
            address(&[outer_id, inner_id], None, last),
        ),
    ];
    assert_eq!(
        rows(&root),
        expected,
        "each wrapper rounds and clips before its parent"
    );
}

#[test]
fn frozen_groups_publish_the_matching_point_once_per_instance() {
    let mut child = Timeline::with_tracks(1);
    child
        .insert_clip(0, color(Time::ZERO, ms(3000), Time::ZERO))
        .unwrap();
    child.add_marker(ms(1000) - Time(1), "Before frozen sample");
    let matching = child.add_marker(ms(1000), "Matching");
    child.add_marker(ms(1000) + Time(1), "After frozen sample");
    let mut root = Timeline::with_tracks(1);
    let mut wrapper = Clip::new(
        ms(2000),
        ms(2000),
        ClipSource::Group(Box::new(Group::new(child))),
        ms(1000),
        Some(ms(3000)),
    );
    wrapper.speed = Speed::STILL;
    let first = root.insert_clip(0, wrapper.clone()).unwrap();
    let wrapper_point = root
        .add_clip_marker(first, ms(3000), "Frozen wrapper")
        .unwrap();
    wrapper.start = ms(5000);
    wrapper.duration = ms(1000);
    let second = root.insert_clip(0, wrapper).unwrap();
    root.validate().unwrap();
    assert_eq!(
        rows(&root),
        vec![
            (
                ms(2000),
                "Frozen wrapper".into(),
                address(&[], Some(first), wrapper_point)
            ),
            (
                ms(2000),
                "Matching".into(),
                address(&[first], None, matching)
            ),
            (
                ms(5000),
                "Matching".into(),
                address(&[second], None, matching)
            ),
        ],
        "a held sample has one marker occurrence, not a duration or repeated points"
    );
}

#[test]
fn trimmed_metadata_is_editable_and_removed_maximum_ids_can_be_reused() {
    let mut timeline = Timeline::with_tracks(1);
    let clip = timeline
        .insert_clip(
            0,
            Clip::new(
                ms(2000),
                ms(4000),
                ClipSource::Color([0, 0, 0, 255]),
                ms(4000),
                Some(ms(10000)),
            ),
        )
        .unwrap();
    let id = timeline
        .add_clip_marker(clip, ms(3000), "Original")
        .unwrap();
    let selected = address(&[], Some(clip), id);
    timeline
        .set_clip_marker(clip, id, ms(9000), "Hidden metadata")
        .unwrap();
    assert!(timeline.resolved_markers().is_empty());
    let stored = &timeline.clip(clip).unwrap().markers[0];
    assert_eq!(
        (stored.id, stored.source_time, stored.label.as_str()),
        (id, ms(9000), "Hidden metadata")
    );
    timeline
        .set_clip_marker(clip, id, ms(5000), "Returned")
        .unwrap();
    assert_eq!(
        rows(&timeline),
        vec![(ms(3000), "Returned".into(), selected.clone())]
    );
    timeline.remove_clip_marker(clip, id).unwrap();
    let replacement = timeline
        .add_clip_marker(clip, ms(4000), "Different marker")
        .unwrap();
    assert_eq!(
        replacement, id,
        "ordinary delete/add really can reuse the same local address"
    );
    assert_eq!(
        rows(&timeline),
        vec![(ms(4000), "Different marker".into(), selected)]
    );
    timeline.validate().unwrap();
}
