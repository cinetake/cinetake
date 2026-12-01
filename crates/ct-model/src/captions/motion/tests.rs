//! Pose curves, bounded canonical timing and serialization of caption motion.

use super::*;
use crate::captions::Caption;

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

#[test]
fn every_style_starts_invisible_and_ends_exactly_at_rest() {
    for style in CaptionMotionStyle::ALL {
        let start = style.pose(0.0);
        assert!(
            start.scale == 0.0 || start.opacity == 0.0,
            "{style:?} starts invisible: {start:?}"
        );
        assert_eq!(style.pose(1.0), CaptionMotionPose::REST, "{style:?}");
        // Out-of-range and non-finite progress never escapes the curve.
        assert_eq!(style.pose(1.5), CaptionMotionPose::REST, "{style:?}");
        assert_eq!(style.pose(-1.0), style.pose(0.0), "{style:?}");
        assert_eq!(style.pose(f32::NAN), style.pose(0.0), "{style:?}");
        for step in 0..=100 {
            let pose = style.pose(step as f32 / 100.0);
            assert!(pose.scale.is_finite() && pose.scale >= 0.0, "{style:?}");
            assert!((0.0..=1.0).contains(&pose.opacity), "{style:?}");
            assert!(pose.lift.is_finite(), "{style:?}");
        }
    }
}

#[test]
fn pop_overshoots_slightly_and_grow_does_not() {
    let samples = |style: CaptionMotionStyle| -> Vec<CaptionMotionPose> {
        (0..=200)
            .map(|step| style.pose(step as f32 / 200.0))
            .collect()
    };
    let pop = samples(CaptionMotionStyle::Pop);
    let peak = pop.iter().map(|pose| pose.scale).fold(0.0, f32::max);
    assert!(peak > 1.05 && peak < 1.15, "small overshoot: {peak}");
    assert!(
        pop.iter()
            .all(|pose| pose.lift == 0.0 && pose.opacity == 1.0)
    );

    let grow = samples(CaptionMotionStyle::Grow);
    assert!(grow.windows(2).all(|pair| pair[0].scale <= pair[1].scale));
    assert!(
        grow.iter()
            .all(|pose| pose.scale <= 1.0 && pose.lift == 0.0)
    );
    let half = CaptionMotionStyle::Grow.pose(0.5);
    assert_eq!(
        half.scale,
        Easing::EaseOut.apply(0.5),
        "shared easing curve"
    );
}

#[test]
fn bounce_drops_from_above_and_rise_comes_from_below() {
    let bounce: Vec<_> = (0..=200)
        .map(|step| CaptionMotionStyle::Bounce.pose(step as f32 / 200.0))
        .collect();
    assert_eq!(bounce[0].lift, -1.0, "one caption height above its slot");
    assert!(
        bounce
            .iter()
            .all(|pose| pose.lift <= 0.0 && pose.scale == 1.0)
    );
    // It touches the slot, rebounds and settles: the lift is not monotonic.
    let touches = bounce.iter().position(|pose| pose.lift > -0.01).unwrap();
    assert!(bounce[touches..].iter().any(|pose| pose.lift < -0.1));
    assert!(bounce[100].opacity == 1.0 && bounce[10].opacity < 1.0);

    let rise: Vec<_> = (0..=200)
        .map(|step| CaptionMotionStyle::Rise.pose(step as f32 / 200.0))
        .collect();
    assert_eq!(rise[0].lift, 0.5, "half a caption height below its slot");
    assert_eq!(rise[0].opacity, 0.0);
    assert!(rise.windows(2).all(|pair| pair[0].lift >= pair[1].lift
        && pair[0].opacity <= pair[1].opacity
        && pair[1].scale == 1.0));
}

#[test]
fn authored_duration_is_bounded_and_fits_the_cue() {
    use CaptionMotionStyle::Pop;
    let motion = CaptionMotion::new(Pop, ms(3000), ms(500), false);
    assert_eq!(motion.duration(), ms(500));
    assert!(!motion.has_exit(ms(3000)));
    assert_eq!(motion.progress_at(Time::ZERO), 0.0);
    assert_eq!(motion.progress_at(ms(250)), 0.5);
    assert_eq!(motion.progress_at(ms(500)), 1.0);
    assert_eq!(motion.progress_at(ms(2999)), 1.0);
    assert_eq!(
        motion.progress.durations(ms(3000)),
        Some((ms(500), Time::ZERO))
    );

    let both = CaptionMotion::new(Pop, ms(3000), ms(500), true);
    assert!(both.has_exit(ms(3000)));
    assert_eq!(both.duration(), ms(500));
    assert_eq!(both.progress.durations(ms(3000)), Some((ms(500), ms(500))));
    assert_eq!(both.progress_at(ms(2750)), 0.5);
    assert_eq!(both.progress_at(ms(3000)), 0.0);

    // Bounds: 0.1 s to 2 s.
    assert_eq!(
        CaptionMotion::new(Pop, ms(9000), ms(20), false).duration(),
        ms(100)
    );
    assert_eq!(
        CaptionMotion::new(Pop, ms(9000), ms(5000), false).duration(),
        ms(2000)
    );
    // Short cues shorten the edges: the whole cue, or half of it with an exit.
    let short = CaptionMotion::new(Pop, ms(300), ms(1000), false);
    assert_eq!(
        short.progress.durations(ms(300)),
        Some((ms(300), Time::ZERO))
    );
    let short = CaptionMotion::new(Pop, ms(300), ms(1000), true);
    assert_eq!(short.progress.durations(ms(300)), Some((ms(150), ms(150))));
    // Without a positive length the cue stays at rest.
    for length in [Time::ZERO, Time(1), Time(-5)] {
        let still = CaptionMotion::new(Pop, length, ms(400), true);
        assert!(still.progress.opacity.keyframes.is_empty());
        assert_eq!(still.pose_at(Time::ZERO), CaptionMotionPose::REST);
        assert!(!still.has_exit(ms(2000)));
    }
    assert_eq!(
        CaptionMotion::preset(CaptionMotionStyle::Bounce, ms(5000)).duration(),
        ms(800)
    );
}

#[test]
fn changing_the_style_keeps_the_curve_and_its_phase() {
    let mut motion = CaptionMotion::new(CaptionMotionStyle::Pop, ms(2000), ms(400), true);
    motion.progress.shift(Time(-7));
    let rise = motion.with_style(CaptionMotionStyle::Rise);
    assert_eq!(rise.progress, motion.progress);
    assert_eq!(rise.style, CaptionMotionStyle::Rise);
}

fn keys(motion: &CaptionMotion) -> Vec<(Time, f32)> {
    motion
        .progress
        .opacity
        .keyframes
        .iter()
        .map(|key| (key.time, key.value))
        .collect()
}

/// Every sample before `until` is unchanged: the entrance and its kept phase.
fn assert_same_until(before: &CaptionMotion, after: &CaptionMotion, until: Time) {
    let mut local = ms(-1000);
    while local <= until {
        assert_eq!(
            before.progress_at(local),
            after.progress_at(local),
            "at {local:?}"
        );
        local += ms(10);
    }
}

#[test]
fn the_exit_toggle_changes_only_the_exit_and_keeps_the_entrance_phase() {
    use CaptionMotionStyle::Pop;
    // A 2 s Pop cue (entrance 0.3 s) whose start was trimmed 0.5 s to the right:
    // the entrance is over before the cue begins, so it starts at rest.
    let mut trimmed = CaptionMotion::new(Pop, ms(2000), ms(300), false);
    trimmed.progress.shift(ms(-500));
    let length = ms(1500);
    assert_eq!(trimmed.progress_at(Time::ZERO), 1.0);
    assert!(!trimmed.has_exit(length));
    let on = trimmed.with_exit(length, true).unwrap();
    on.validate().unwrap();
    assert!(on.has_exit(length));
    assert_eq!(on.progress_at(Time::ZERO), 1.0, "no entrance comes back");
    assert_same_until(&trimmed, &on, ms(1200));
    assert_eq!(
        keys(&on),
        vec![
            (ms(-500), 0.0),
            (ms(-200), 1.0),
            (ms(1200), 1.0),
            (ms(1500), 0.0)
        ],
        "a matching 0.3 s exit"
    );
    assert_eq!(on.progress_at(ms(1350)), 0.5);
    assert_eq!(on.with_exit(length, false), Some(trimmed.clone()));
    assert_eq!(on.with_exit(length, true), Some(on.clone()), "idempotent");

    // The tail of a split 0.15 s into the entrance continues at half progress.
    let mut tail = CaptionMotion::new(Pop, ms(2000), ms(300), false);
    tail.progress.shift(ms(-150));
    let length = ms(1850);
    let on = tail.with_exit(length, true).unwrap();
    assert_eq!(on.progress_at(Time::ZERO), 0.5, "the phase stays");
    assert_same_until(&tail, &on, ms(1550));
    assert_eq!(on.progress_at(ms(1850)), 0.0);
    assert_eq!(on.with_exit(length, false), Some(tail));

    // A speed break inside the entrance: the whole rising run is the entrance.
    let mut broken = CaptionMotion::new(Pop, ms(2000), ms(300), false);
    broken.progress.split_at(ms(100));
    broken.progress.map_times(|time| {
        if time <= ms(100) {
            time
        } else {
            ms(100) + Time((time - ms(100)).ticks() * 2)
        }
    });
    let length = ms(3900);
    assert_eq!(broken.duration(), ms(500), "both segments of the entrance");
    let on = broken.with_exit(length, true).unwrap();
    on.validate().unwrap();
    assert_same_until(&broken, &on, ms(3400));
    assert_eq!(on.progress_at(ms(3400)), 1.0);
    assert_eq!(on.progress_at(ms(3650)), 0.5, "the exit matches 0.5 s");
    assert_eq!(on.duration(), ms(500), "the entrance is not shortened");
    assert_eq!(on.with_exit(length, false), Some(broken));
}

#[test]
fn exits_follow_the_cue_end_and_refuse_when_they_do_not_fit() {
    use CaptionMotionStyle::{Grow, Pop};
    // Canonical curves keep their canonical bytes both ways.
    let plain = CaptionMotion::new(Grow, ms(3000), ms(500), false);
    let both = CaptionMotion::new(Grow, ms(3000), ms(500), true);
    assert_eq!(plain.with_exit(ms(3000), true), Some(both.clone()));
    assert_eq!(both.with_exit(ms(3000), false), Some(plain.clone()));
    let half = CaptionMotion::new(Grow, ms(1000), ms(500), false);
    assert_eq!(
        half.with_exit(ms(1000), true),
        Some(CaptionMotion::new(Grow, ms(1000), ms(500), true))
    );
    // A short canonical cue has no phase to keep: both edges share it, like `new`.
    let short = CaptionMotion::new(Pop, ms(300), ms(1000), false);
    assert_eq!(
        short.with_exit(ms(300), true),
        Some(CaptionMotion::new(Pop, ms(300), ms(1000), true))
    );

    // An end trim before the exit hides it: the cue has no exit, and adding one
    // places it at the new end instead of the hidden one.
    assert!(!both.has_exit(ms(2000)));
    assert!(both.has_exit(ms(2600)), "a trim into the exit keeps it");
    assert_eq!(
        both.with_exit(ms(2000), true),
        Some(CaptionMotion::new(Grow, ms(2000), ms(500), true))
    );
    assert_eq!(
        both.with_exit(ms(2600), false),
        Some(CaptionMotion::new(Grow, ms(2600), ms(500), false))
    );
    assert_eq!(both.with_exit(ms(2000), false), Some(both.clone()));

    // The head of a split inside the entrance ends before it settles: no room.
    let head = CaptionMotion::new(Pop, ms(2000), ms(400), false);
    assert_eq!(head.with_exit(ms(200), true), None);
    assert_eq!(head.with_exit(ms(200), false), Some(head.clone()));
    // A motion held at its start pose has nothing to leave from.
    let hidden = CaptionMotion {
        style: Pop,
        progress: head.progress.held_at(Time::ZERO),
    };
    assert_eq!(hidden.with_exit(ms(2000), true), None);
    for length in [Time::ZERO, Time(-5)] {
        assert_eq!(plain.with_exit(length, true), None);
    }

    // A curve at rest without keys gets the style's default exit and loses it
    // again exactly.
    let rest = CaptionMotion::new(Pop, Time::ZERO, ms(400), false);
    assert!(rest.progress.opacity.keyframes.is_empty());
    let on = rest.with_exit(ms(2000), true).unwrap();
    assert_eq!(
        keys(&on),
        vec![(Time::ZERO, 1.0), (ms(1700), 1.0), (ms(2000), 0.0)]
    );
    assert_eq!(on.with_exit(ms(2000), false), Some(rest));
}

#[test]
fn serialization_is_used_only_and_strict() {
    let legacy = r#"{"id":7,"start":0,"end":705600000,"text":"Old"}"#;
    let cue: Caption = serde_json::from_str(legacy).unwrap();
    assert_eq!(cue.motion, None);
    assert_eq!(serde_json::to_string(&cue).unwrap(), legacy);

    let mut cue = cue;
    cue.motion = Some(CaptionMotion::new(
        CaptionMotionStyle::Bounce,
        ms(1000),
        ms(400),
        false,
    ));
    let json = serde_json::to_string(&cue).unwrap();
    assert!(
        json.contains(r#""motion":{"style":"Bounce","progress":{"#),
        "{json}"
    );
    assert_eq!(serde_json::from_str::<Caption>(&json).unwrap(), cue);
    let unknown = json.replace(r#""style":"Bounce","#, r#""style":"Bounce","extra":1,"#);
    assert!(serde_json::from_str::<Caption>(&unknown).is_err());
    let style = json.replace("Bounce", "Wobble");
    assert!(serde_json::from_str::<Caption>(&style).is_err());
}
