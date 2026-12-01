use super::*;
use ct_model::{Clip, ClipSource};
fn ms(n: i64) -> Time {
    Time::from_millis(n)
}
fn fixture() -> Project {
    let mut p = Project::default();
    p.timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(4000),
                ClipSource::Color([20, 40, 60, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    p.timeline
        .captions
        .add(ms(500), ms(1500), "Literal cue".into());
    p
}
#[test]
fn exact_range_refuses_small_clip_or_cue_survivors_and_keeps_guarded_gap_noop() {
    for (start, end) in [
        (Time(1), ms(2000)),
        (ms(100), ms(4000) - Time(1)),
        (ms(500) + Time(1), ms(2000)),
        (Time::ZERO, ms(1500) - Time(1)),
    ] {
        let mut p = fixture();
        let before = p.clone();
        assert!(delete(&mut p, start, end, false).is_err());
        assert_eq!(
            p, before,
            "neither a tiny retained clip nor cue is silently discarded"
        );
    }
    let mut p = Project::default();
    for at in [0, 3000] {
        p.timeline
            .insert_clip(
                0,
                Clip::new(
                    ms(at),
                    ms(1000),
                    ClipSource::Color([1, 2, 3, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
    }
    let before = p.clone();
    let result = delete(&mut p, ms(1500), ms(2500), false).unwrap();
    assert!(result.removed.is_empty() && result.created.is_empty());
    assert_eq!(p, before);
    p.timeline.tracks[0].locked = true;
    let locked = p.clone();
    assert!(matches!(
        delete(&mut p, ms(1500), ms(2500), false),
        Err(EditError::Locked)
    ));
    assert_eq!(p, locked);
}
