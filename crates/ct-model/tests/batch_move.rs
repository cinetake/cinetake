//! Simultaneous exact offsets used by multi-target audio alignment.
use ct_model::captions::CaptionFade;
use ct_model::{
    Clip, ClipId, ClipSource, EditError, EditLinkId, LinkId, SyncGroupId, Time, Timeline,
};

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

fn add(timeline: &mut Timeline, track: usize, start: i64) -> ClipId {
    timeline
        .insert_clip(
            track,
            Clip::new(
                ms(start),
                ms(1000),
                ClipSource::Color([30, 80, 120, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap()
}

#[test]
fn exact_batch_swap_maps_each_caption_once_and_keeps_identity_and_fade() {
    let mut timeline = Timeline::with_tracks(1);
    let first = add(&mut timeline, 0, 0);
    let second = add(&mut timeline, 0, 2000);
    timeline.captions.add(ms(100), ms(900), "First".into());
    timeline.captions.add(ms(2100), ms(2900), "Second".into());
    timeline.captions.cues[0].identifier = Some("original-vtt-id".into());
    timeline.captions.cues[0].settings = "align:start".into();
    timeline.captions.cues[0].fade =
        Some(CaptionFade::with_durations(ms(800), ms(200), ms(100)).unwrap());
    let before = timeline.clone();
    timeline
        .move_clips_with_deltas(&[(first, ms(2000)), (second, -ms(2000))])
        .unwrap();
    assert_eq!(timeline.tracks[0].id, before.tracks[0].id);
    assert_eq!(
        timeline.tracks[0]
            .clips
            .iter()
            .map(|c| c.id)
            .collect::<Vec<_>>(),
        [second, first]
    );
    assert_eq!(timeline.clip(first).unwrap().start, ms(2000));
    assert_eq!(timeline.clip(second).unwrap().start, Time::ZERO);
    for (original, delta) in before.captions.cues.iter().zip([ms(2000), -ms(2000)]) {
        let mut expected = original.clone();
        expected.start += delta;
        expected.end += delta;
        let actual = timeline
            .captions
            .cues
            .iter()
            .find(|cue| cue.id == original.id)
            .unwrap();
        assert_eq!(actual, &expected);
    }
    timeline.validate().unwrap();
}

#[test]
fn exact_batch_requires_complete_transitive_closures_including_locked_members() {
    let mut timeline = Timeline::with_tracks(4);
    let a = add(&mut timeline, 0, 500);
    let b = add(&mut timeline, 1, 1000);
    let c = add(&mut timeline, 2, 1000);
    let independent = add(&mut timeline, 3, 2000);
    let link = EditLinkId(90);
    timeline.tracks[0].clips[0].edit_link = Some(link);
    timeline.tracks[1].clips[0].edit_link = Some(link);
    timeline.tracks[1].clips[0].sync_group = Some(SyncGroupId(91));
    timeline.tracks[2].clips[0].sync_group = Some(SyncGroupId(91));
    timeline.tracks[0].clips[0].link = Some(LinkId(92));
    timeline.tracks[3].clips[0].link = Some(LinkId(92));
    timeline.validate().unwrap();
    let before = timeline.clone();
    assert_eq!(
        timeline.move_clips_with_deltas(&[(a, ms(200)), (b, ms(200))]),
        Err(EditError::Overlap)
    );
    assert_eq!(timeline, before);
    assert_eq!(
        timeline.move_clips_with_deltas(&[(a, ms(200)), (b, ms(200)), (c, ms(201))]),
        Err(EditError::Overlap)
    );
    assert_eq!(timeline, before);
    timeline.tracks[2].locked = true;
    let locked = timeline.clone();
    assert_eq!(
        timeline.move_clips_with_deltas(&[(a, ms(200)), (b, ms(200))]),
        Err(EditError::Locked)
    );
    assert_eq!(timeline, locked);
    timeline.tracks[2].locked = false;
    timeline
        .move_clips_with_deltas(&[(a, ms(200)), (b, ms(200)), (c, ms(200))])
        .unwrap();
    assert_eq!(timeline.clip(a).unwrap().start, ms(700));
    assert_eq!(timeline.clip(b).unwrap().start, ms(1200));
    assert_eq!(timeline.clip(c).unwrap().start, ms(1200));
    assert_eq!(timeline.clip(independent), before.clip(independent));
    for id in [a, b, c] {
        let old = before.clip(id).unwrap();
        let new = timeline.clip(id).unwrap();
        assert_eq!(
            (new.link, new.edit_link, new.sync_group),
            (old.link, old.edit_link, old.sync_group)
        );
        assert_eq!(
            (new.source_in, new.source_len, new.duration, new.speed),
            (old.source_in, old.source_len, old.duration, old.speed)
        );
    }
    timeline.validate().unwrap();
}

#[test]
fn exact_batch_conflicts_and_checked_clock_failures_leave_the_whole_timeline_unchanged() {
    let mut timeline = Timeline::with_tracks(2);
    let a = add(&mut timeline, 0, 0);
    add(&mut timeline, 0, 3000);
    let b = add(&mut timeline, 1, 5000);
    timeline.captions.add(ms(100), ms(900), "Retained".into());
    let before = timeline.clone();
    for (moves, error) in [
        (vec![(a, ms(3000)), (b, -ms(5000))], EditError::Overlap),
        (vec![(a, Time::MAX), (b, -ms(5000))], EditError::InvalidTime),
        (vec![(a, Time(-1)), (b, -ms(5000))], EditError::InvalidTime),
        (vec![(b, Time(i64::MIN))], EditError::InvalidTime),
        (vec![(a, Time::ZERO), (a, Time::ZERO)], EditError::Overlap),
        (vec![(ClipId(99999), Time::ZERO)], EditError::NotFound),
        (vec![], EditError::Nothing),
    ] {
        assert_eq!(timeline.move_clips_with_deltas(&moves), Err(error));
        assert_eq!(timeline, before);
    }
    timeline
        .move_clips_with_deltas(&[(a, Time::ZERO), (b, Time::ZERO)])
        .unwrap();
    assert_eq!(timeline, before);
    timeline.tracks[1].locked = true;
    let locked = timeline.clone();
    assert_eq!(
        timeline.move_clips_with_deltas(&[(b, Time::ZERO)]),
        Err(EditError::Locked)
    );
    assert_eq!(timeline, locked);
    timeline.tracks[1].locked = false;
    timeline.set_magnetic(1, true).unwrap();
    let magnetic = timeline.clone();
    assert_eq!(
        timeline.move_clips_with_deltas(&[(b, Time::ZERO)]),
        Err(EditError::Overlap)
    );
    assert_eq!(timeline, magnetic);
}

#[test]
fn exact_batch_accepts_exact_max_end_and_preserves_saved_singleton_group() {
    let mut timeline = Timeline::with_tracks(1);
    let id = add(&mut timeline, 0, 0);
    timeline.tracks[0].clips[0].sync_group = Some(SyncGroupId(87));
    let delta = Time(i64::MAX - ms(1000).ticks());
    timeline.move_clips_with_deltas(&[(id, delta)]).unwrap();
    let clip = timeline.clip(id).unwrap();
    assert_eq!(clip.start, delta);
    assert_eq!(clip.end(), Time::MAX);
    assert_eq!(clip.sync_group, Some(SyncGroupId(87)));
    timeline.validate().unwrap();
    let before = timeline.clone();
    assert_eq!(
        timeline.move_clips_with_deltas(&[(id, Time(1))]),
        Err(EditError::InvalidTime)
    );
    assert_eq!(timeline, before);
}

#[test]
fn exact_batch_refuses_transition_changes_on_a_stationary_neighbour() {
    use ct_model::Edge;
    use ct_model::transition::{Transition, TransitionKind};
    let mut timeline = Timeline::with_tracks(1);
    let moved = add(&mut timeline, 0, 0);
    let stationary = add(&mut timeline, 0, 3000);
    timeline
        .set_transition(
            moved,
            Edge::End,
            Some(Transition {
                kind: TransitionKind::Fade,
                duration: ms(200),
                easing: None,
            }),
        )
        .unwrap();
    timeline
        .set_transition(
            stationary,
            Edge::Start,
            Some(Transition {
                kind: TransitionKind::FadeThroughWhite,
                duration: ms(300),
                easing: None,
            }),
        )
        .unwrap();
    let before = timeline.clone();
    // Touching these edges would copy the moved clip's outgoing transition onto
    // the stationary neighbour. Exact alignment must refuse that implicit edit.
    assert_eq!(
        timeline.move_clips_with_deltas(&[(moved, ms(2000))]),
        Err(EditError::Overlap)
    );
    assert_eq!(timeline, before);
    timeline
        .move_clips_with_deltas(&[(moved, ms(1000))])
        .unwrap();
    assert_eq!(timeline.clip(moved).unwrap().start, ms(1000));
    assert_eq!(timeline.clip(stationary), before.clip(stationary));
    assert_eq!(
        timeline.clip(moved).unwrap().transitions,
        before.clip(moved).unwrap().transitions
    );
}
