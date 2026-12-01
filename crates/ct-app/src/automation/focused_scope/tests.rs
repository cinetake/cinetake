//! Refresh fixed-point and evaluated-clock guards; no editor or source I/O.
use super::*;
use ct_model::{Clip, Group, Speed};

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}
fn picture(id: u64) -> Clip {
    let mut clip = Clip::new(
        Time::ZERO,
        ms(2000),
        ClipSource::Color([10, 20, 30, 255]),
        Time::ZERO,
        None,
    );
    clip.id = ClipId(id);
    clip
}
fn wrapper(id: u64, timeline: Timeline) -> Clip {
    let mut clip = Clip::new(
        Time::ZERO,
        ms(2000),
        ClipSource::Group(Box::new(Group::new(timeline))),
        Time::ZERO,
        Some(ms(2000)),
    );
    clip.id = ClipId(id);
    clip
}
fn child(id: u64) -> Timeline {
    let mut child = Timeline::with_tracks(2);
    child.tracks[0].clips.push(picture(id));
    child
}
fn root() -> Timeline {
    let mut root = Timeline::with_tracks(2);
    root.tracks[0].clips.push(wrapper(50, child(70)));
    root.tracks[1].clips.push(wrapper(60, child(80)));
    root
}
fn refused(root: &Timeline, path: &[ClipId], incoming: Time, code: Code) -> Failure {
    let original = root.clone();
    let error = admit(root, path, incoming).unwrap_err();
    assert_eq!(error.code, code);
    assert_eq!(root, &original);
    error
}
fn child_mut(root: &mut Timeline) -> &mut Timeline {
    let ClipSource::Group(group) = &mut root.tracks[0].clips[0].source else {
        panic!()
    };
    &mut group.timeline
}

#[test]
fn focused_scope_is_a_safe_unchanged_refresh_fixed_point_with_exact_local_ancestry_and_clocks() {
    let root = root();
    let original = root.clone();
    assert!(admit(&root, &[ClipId(50)], ms(2000)).is_ok());
    assert_eq!(root, original);
    let mut normal = root.clone();
    normal.refresh_group_lengths();
    assert_eq!(normal, root);
    refused(&root, &[], ms(1), Code::InvalidEdit);
    refused(&root, &[ClipId(50)], ms(2001), Code::InvalidEdit);
    refused(&root, &[ClipId(50)], Time(-1), Code::InvalidEdit);
    refused(&root, &[ClipId(999)], ms(1), Code::NotFound);
    refused(&root, &[ClipId(50), ClipId(70)], ms(1), Code::InvalidEdit);
    let mut locked = root.clone();
    locked.tracks[0].locked = true;
    refused(&locked, &[ClipId(50)], ms(1), Code::Locked);
    let mut duplicate = root.clone();
    duplicate.tracks[1].clips[0].id = ClipId(50);
    refused(&duplicate, &[ClipId(50)], ms(1), Code::InvalidEdit);

    // Equal public IDs are local to distinct compositions, never a global match.
    let mut nested = root.clone();
    child_mut(&mut nested).tracks[0].clips = vec![wrapper(50, child(90))];
    assert!(admit(&nested, &[ClipId(50), ClipId(50)], ms(2000)).is_ok());
    let mut normal = nested.clone();
    normal.refresh_group_lengths();
    assert_eq!(normal, nested);

    let mut trimmed = root.clone();
    let clip = &mut trimmed.tracks[0].clips[0];
    clip.duration = Time(MIN_CLIP_DURATION.ticks() + 1);
    clip.speed = Speed::from_ppm(100_000);
    let literal_span = (MIN_CLIP_DURATION.ticks() + 1).div_euclid(10);
    clip.source_in = Time(ms(2000).ticks() - literal_span);
    assert!(admit(&trimmed, &[ClipId(50)], ms(2000)).is_ok());
    let mut normal = trimmed.clone();
    normal.refresh_group_lengths();
    assert_eq!(normal, trimmed);

    let mut captions = root.clone();
    child_mut(&mut captions)
        .captions
        .add(Time::ZERO, ms(3000), "Caption defines local end".into());
    captions.tracks[0].clips[0].duration = ms(3000);
    captions.tracks[0].clips[0].source_len = Some(ms(3000));
    assert!(admit(&captions, &[ClipId(50)], ms(3000)).is_ok());
    let mut normal = captions.clone();
    normal.refresh_group_lengths();
    assert_eq!(normal, captions);

    let mut stale = root.clone();
    stale.tracks[0].clips[0].duration = ms(1500);
    stale.tracks[0].clips[0].source_len = Some(ms(1500));
    refused(&stale, &[ClipId(50)], ms(1000), Code::InvalidEdit);
    let mut unrelated = root.clone();
    unrelated.tracks[1].clips[0].source_len = None;
    refused(&unrelated, &[ClipId(50)], ms(1000), Code::InvalidEdit);

    // A full wrapper checks start+child_end before !magnetic, even though the
    // magnetic flag prevents the subsequent duration assignment.
    let mut sibling_overflow = root.clone();
    sibling_overflow.tracks[0].magnetic = true;
    sibling_overflow.tracks[0].clips[0].start = Time(i64::MAX - 1);
    let mut next = picture(100);
    next.start = Time(i64::MAX);
    next.duration = Time::ZERO;
    sibling_overflow.tracks[0].clips.push(next);
    assert!(
        refused(&sibling_overflow, &[ClipId(50)], ms(1), Code::InvalidEdit)
            .message
            .contains("sibling boundary")
    );

    // A final combined source end could fit while the old span cast wraps.
    let mut span_overflow = root.clone();
    let clip = &mut span_overflow.tracks[0].clips[0];
    clip.duration = Time(i64::MAX);
    clip.speed = Speed::from_ppm(2_000_000);
    clip.source_in = Time(i64::MIN);
    clip.source_len = Some(Time(i64::MAX));
    assert!(
        refused(&span_overflow, &[ClipId(50)], ms(1), Code::InvalidEdit)
            .message
            .contains("source span")
    );
    let mut out_overflow = root.clone();
    let clip = &mut out_overflow.tracks[0].clips[0];
    clip.source_in = Time(i64::MAX - 1);
    clip.source_len = Some(Time(i64::MAX));
    assert!(
        refused(&out_overflow, &[ClipId(50)], ms(1), Code::InvalidEdit)
            .message
            .contains("source end")
    );
    let mut last_overflow = root.clone();
    let clip = &mut child_mut(&mut last_overflow).tracks[0].clips[0];
    clip.start = Time(i64::MAX);
    refused(&last_overflow, &[ClipId(50)], ms(1), Code::InvalidEdit);

    let mut deep = child(120);
    for level in 0..=MAX_GROUP_DEPTH {
        let mut parent = Timeline::with_tracks(1);
        parent.tracks[0]
            .clips
            .push(wrapper(200 + level as u64, deep));
        deep = parent;
    }
    let top = deep.tracks[0].clips[0].id;
    refused(&deep, &[top], ms(1), Code::InvalidEdit);
}
