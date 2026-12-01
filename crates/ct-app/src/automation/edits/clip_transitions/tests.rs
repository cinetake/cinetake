//! Generated metadata only; Root owns actual MCP/preview/export/Undo acceptance.
use super::*;
use ct_model::{
    ClipSource, MediaId,
    animation::Easing,
    transition::{Direction, TransitionKind},
};

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}
fn transition(duration: Time) -> Transition {
    Transition {
        kind: TransitionKind::Wipe(Direction::Right),
        duration,
        easing: Some(Easing::EaseInOut),
    }
}
fn fixture() -> (Timeline, ClipId, ClipId) {
    let mut timeline = Timeline::with_tracks(2);
    let first = timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(2000),
                ClipSource::Color([40, 80, 160, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let second = timeline
        .insert_clip(
            0,
            Clip::new(
                ms(2000),
                ms(2000),
                ClipSource::Color([160, 80, 40, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    timeline.tracks[0].clips[0].transitions.start = Some(Transition {
        kind: TransitionKind::Fade,
        duration: ms(100),
        easing: None,
    });
    timeline.tracks[0].clips[1].transitions.end = Some(Transition {
        kind: TransitionKind::Blur,
        duration: ms(200),
        easing: None,
    });
    timeline
        .captions
        .add(ms(500), ms(1000), "Saved manual caption".into());
    timeline.add_marker(ms(1000), "Saved marker");
    (timeline, first, second)
}

#[test]
fn single_pair_both_side_equality_and_recovery_clear_match_only_the_model_delta() {
    let (mut timeline, first, second) = fixture();
    let original = timeline.clone();
    let desired = transition(ms(400));
    let mut expected = timeline.clone();
    expected
        .set_transition(first, Edge::End, Some(desired))
        .unwrap();
    set(&mut timeline, first, ClipTrimEdge::End, desired).unwrap();
    assert_eq!(timeline, expected);
    assert_eq!(timeline.clip(first).unwrap().transitions.end, Some(desired));
    assert_eq!(
        timeline.clip(second).unwrap().transitions.start,
        Some(desired)
    );
    assert_eq!(
        timeline.clip(first).unwrap().transitions.start,
        original.clip(first).unwrap().transitions.start
    );
    assert_eq!(
        timeline.clip(second).unwrap().transitions.end,
        original.clip(second).unwrap().transitions.end
    );
    let same = timeline.clone();
    set(&mut timeline, second, ClipTrimEdge::Start, desired).unwrap();
    assert_eq!(timeline, same, "both equal edges are a no-op");
    timeline.tracks[0].clips[1].transitions.start = Some(transition(ms(300)));
    set(&mut timeline, first, ClipTrimEdge::End, desired).unwrap();
    assert_eq!(
        timeline, same,
        "equal chosen edge still repairs a different paired edge"
    );
    clear(&mut timeline, second, ClipTrimEdge::Start).unwrap();
    assert_eq!(timeline, original);
    clear(&mut timeline, first, ClipTrimEdge::End).unwrap();
    assert_eq!(timeline, original, "both absent edges are a no-op");
    timeline.tracks[0].clips[0].transitions.end = Some(transition(Time(i64::MIN)));
    timeline.tracks[0].clips[1].transitions.start = Some(transition(Time::MAX));
    clear(&mut timeline, first, ClipTrimEdge::End).unwrap();
    assert_eq!(
        timeline, original,
        "unsafe old selected duration is not evaluated for removal"
    );
    set(&mut timeline, first, ClipTrimEdge::Start, desired).unwrap();
    let mut single = original.clone();
    single
        .set_transition(first, Edge::Start, Some(desired))
        .unwrap();
    assert_eq!(
        timeline, single,
        "unpaired start uses the ordinary single-edge semantics"
    );
    let mut expected_allocator = original.clone();
    assert_eq!(
        timeline.new_clip_id(),
        expected_allocator.new_clip_id(),
        "setting effects consumes no structural IDs"
    );
}

#[test]
fn invalid_fit_locks_sources_ids_and_unsafe_clock_intermediates_refuse_without_clamping() {
    let (original, id, _) = fixture();
    for duration in [Time::ZERO, Time(-1), Time(1), ms(10_001), ms(1900)] {
        let mut timeline = original.clone();
        assert!(set(&mut timeline, id, ClipTrimEdge::End, transition(duration)).is_err());
        assert_eq!(
            timeline, original,
            "the requested duration must never be silently fitted"
        );
    }
    for reason in 0..6 {
        let mut timeline = original.clone();
        let target = if reason == 0 { ClipId(u64::MAX) } else { id };
        match reason {
            1 => timeline.tracks[0].clips[1].id = id,
            2 => timeline.tracks[0].locked = true,
            3 => {
                timeline.tracks[0].clips[0].source = ClipSource::Media {
                    media: MediaId(7),
                    video_stream: None,
                    audio_stream: Some(3),
                }
            }
            4 => timeline.tracks[0].clips[0].start = Time::MAX,
            _ => timeline.tracks[0].clips[0].source_in = Time::MAX,
        }
        let before = timeline.clone();
        assert!(
            set(
                &mut timeline,
                target,
                ClipTrimEdge::End,
                transition(ms(400))
            )
            .is_err()
        );
        assert!(clear(&mut timeline, target, ClipTrimEdge::End).is_err());
        assert_eq!(timeline, before, "reason {reason}");
    }
}
