use crate::animation::Easing;
use crate::behavior::{Behavior, BehaviorKind, BehaviorPhase};
use crate::motion::{CornerPin, MotionPath};
use crate::{Clip, ClipSource, Time, Timeline};

fn s(value: f64) -> Time {
    Time::from_seconds(value)
}

#[test]
fn behavior_phases_have_stable_endpoints_and_repeatable_cycles() {
    let enter = Behavior::new(BehaviorKind::Fade, BehaviorPhase::Entry, s(4.0));
    assert_eq!(enter.sample(s(0.0)).opacity, 0.0);
    assert_eq!(enter.sample(s(1.0)).opacity, 1.0);
    let exit = Behavior::new(BehaviorKind::Fade, BehaviorPhase::Exit, s(4.0));
    assert_eq!(exit.sample(s(0.0)).opacity, 1.0);
    assert_eq!(exit.sample(s(4.0)).opacity, 0.0);
    let mut pulse = Behavior::new(BehaviorKind::Pulse, BehaviorPhase::During, s(4.0));
    pulse.cycles = 1.0;
    pulse.amount = 0.2;
    assert!((pulse.sample(s(1.0)).scale - 1.2).abs() < 1e-5);
    assert!((pulse.sample(s(3.0)).scale - 0.8).abs() < 1e-5);
}

#[test]
fn presets_leave_no_residual_motion_outside_their_active_phase() {
    for kind in BehaviorKind::ALL {
        for phase in BehaviorPhase::ALL {
            let mut behavior = Behavior::new(kind, phase, s(4.0));
            behavior.cycles = 2.3;
            for time in [s(-1.0), s(5.0)] {
                let value = behavior.sample(time);
                let neutral = phase == BehaviorPhase::During
                    || (phase == BehaviorPhase::Entry && time > s(4.0))
                    || (phase == BehaviorPhase::Exit && time < Time::ZERO);
                if neutral {
                    assert_eq!(
                        value,
                        crate::behavior::BehaviorSample::default(),
                        "{kind:?} {phase:?} {time:?}"
                    );
                }
                if matches!(kind, BehaviorKind::Pulse | BehaviorKind::Shake) {
                    assert_eq!(value.offset, [0.0, 0.0]);
                    assert_eq!(value.scale, 1.0);
                }
            }
        }
    }
}

#[test]
fn curve_interpolates_nodes_and_eases_its_clock() {
    let mut path = MotionPath::new(vec![[0.0, 0.0], [50.0, 30.0], [100.0, 0.0]], s(4.0));
    path.set_easing(Easing::Linear);
    assert_eq!(path.at(s(0.0)), [0.0, 0.0]);
    assert_eq!(path.at(s(2.0)), [50.0, 30.0]);
    assert_eq!(path.at(s(4.0)), [100.0, 0.0]);
    path.set_easing(Easing::EaseIn);
    assert!(path.at(s(2.0))[0] < 50.0);
}

#[test]
fn split_and_trim_do_not_restart_motion_or_behaviors() {
    let mut timeline = Timeline::with_tracks(1);
    let mut clip = Clip::new(
        Time::ZERO,
        s(4.0),
        ClipSource::Color([255; 4]),
        Time::ZERO,
        None,
    );
    clip.transform.behaviors.push(Behavior::new(
        BehaviorKind::Shake,
        BehaviorPhase::During,
        s(4.0),
    ));
    clip.transform.motion_path = Some(MotionPath::new(vec![[0.0, 0.0], [100.0, 50.0]], s(4.0)));
    let original = clip.transform.clone();
    let id = timeline.insert_clip(0, clip).unwrap();
    let right = timeline.split(&[id], s(2.0)).unwrap()[0];
    let after = &timeline.clip(right).unwrap().transform;
    assert_eq!(
        after.motion_path.as_ref().unwrap().at(s(0.5)),
        original.motion_path.as_ref().unwrap().at(s(2.5))
    );
    assert_eq!(
        after.behaviors[0].sample(s(0.5)),
        original.behaviors[0].sample(s(2.5))
    );
}

#[test]
fn baked_transform_freezes_motion_and_corner_keyframes() {
    let mut transform = crate::Transform {
        motion_path: Some(MotionPath::new(vec![[0.0, 0.0], [100.0, 50.0]], s(4.0))),
        ..crate::Transform::default()
    };
    let mut corners = CornerPin::default();
    corners.points[0].set_at(s(0.0), [0.0, 0.0], true);
    corners.points[0].set_at(s(4.0), [0.2, 0.1], true);
    transform.corner_pin = Some(corners);
    transform.behaviors.push(Behavior::new(
        BehaviorKind::Fade,
        BehaviorPhase::Entry,
        s(4.0),
    ));
    let frozen = transform.baked_at(s(0.25));
    assert!(frozen.behaviors.is_empty() && frozen.motion_path.is_none());
    assert_eq!(frozen.position.value, transform.evaluated(s(0.25)).position);
    assert_eq!(frozen.opacity.value, transform.evaluated(s(0.25)).opacity);
    assert!(!frozen.corner_pin.unwrap().points[0].is_animated());
}

#[test]
fn unused_motion_fields_are_absent_from_legacy_json() {
    let json = serde_json::to_string(&crate::Transform::default()).unwrap();
    for key in ["behaviors", "motion_path", "corner_pin"] {
        assert!(!json.contains(key));
    }
}

#[test]
fn each_motion_feature_upgrades_only_while_it_is_used() {
    let mut project = crate::Project::default();
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                s(4.0),
                ClipSource::Color([255; 4]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    for feature in 0..3 {
        let transform = &mut project.timeline.tracks[0].clips[0].transform;
        match feature {
            0 => transform.behaviors.push(Behavior::new(
                BehaviorKind::Fade,
                BehaviorPhase::Entry,
                s(4.0),
            )),
            1 => {
                transform.motion_path =
                    Some(MotionPath::new(vec![[0.0, 0.0], [10.0, 10.0]], s(4.0)))
            }
            _ => transform.corner_pin = Some(CornerPin::default()),
        }
        assert_eq!(project.required_version(), 3);
        let loaded = crate::Project::from_json(&project.to_json(None).unwrap(), None).unwrap();
        assert_eq!(loaded, project);
        project.timeline.tracks[0].clips[0].transform = crate::Transform::default();
        assert_eq!(project.required_version(), 1);
    }
}

fn animated_media() -> (Timeline, crate::ClipId) {
    let mut timeline = Timeline::with_tracks(1);
    let mut clip = Clip::new(
        Time::ZERO,
        s(4.0),
        ClipSource::Media {
            media: crate::MediaId(1),
            video_stream: Some(0),
            audio_stream: None,
        },
        Time::ZERO,
        Some(s(20.0)),
    );
    clip.transform.motion_path = Some(MotionPath::new(vec![[0.0, 0.0], [80.0, 40.0]], s(4.0)));
    clip.transform
        .motion_path
        .as_mut()
        .unwrap()
        .set_easing(Easing::Linear);
    clip.transform.behaviors.push(Behavior::new(
        BehaviorKind::Pulse,
        BehaviorPhase::During,
        s(4.0),
    ));
    let mut pin = CornerPin::default();
    pin.points[0].set_at(Time::ZERO, [0.0, 0.0], true);
    pin.points[0].set_at(s(4.0), [0.2, 0.1], true);
    for key in &mut pin.points[0].keyframes {
        key.easing = Easing::Linear;
    }
    clip.transform.corner_pin = Some(pin);
    let id = timeline.insert_clip(0, clip).unwrap();
    (timeline, id)
}

fn assert_motion_same(a: &crate::Transform, at: Time, b: &crate::Transform, bt: Time) {
    let av = a.evaluated(at);
    let bv = b.evaluated(bt);
    assert!((av.position[0] - bv.position[0]).abs() < 0.01);
    assert!((av.scale - bv.scale).abs() < 0.001);
    for (a, b) in a
        .corner_pin
        .as_ref()
        .unwrap()
        .at(at)
        .into_iter()
        .flatten()
        .zip(b.corner_pin.as_ref().unwrap().at(bt).into_iter().flatten())
    {
        assert!((a - b).abs() < 1e-5);
    }
}

#[test]
fn speed_trim_ripple_and_magnetic_moves_preserve_motion_content() {
    let (mut timeline, id) = animated_media();
    let original = timeline.clip(id).unwrap().transform.clone();
    timeline
        .set_speed(&[id], crate::Speed::from_factor(2.0), None)
        .unwrap();
    assert_motion_same(
        &original,
        s(2.0),
        &timeline.clip(id).unwrap().transform,
        s(1.0),
    );
    timeline.trim_start(id, s(0.5)).unwrap();
    assert_motion_same(
        &original,
        s(2.0),
        &timeline.clip(id).unwrap().transform,
        s(0.5),
    );
    timeline.set_magnetic(0, true).unwrap();
    assert_motion_same(
        &original,
        s(2.0),
        &timeline.clip(id).unwrap().transform,
        s(0.5),
    );
    timeline.delete_range(s(0.25), s(0.5), None, true).unwrap();
    let tail = timeline.tracks[0].clip_at(s(0.5)).unwrap();
    assert_motion_same(&original, s(2.5), &tail.transform, s(0.5) - tail.start);
}

#[test]
fn freeze_and_hold_bake_animation_and_resume_at_the_same_phase() {
    let (mut timeline, id) = animated_media();
    let original = timeline.clip(id).unwrap().transform.clone();
    let stills = timeline.freeze_frame(s(2.0), s(1.0)).unwrap();
    let still = timeline.clip(stills[0]).unwrap();
    assert!(still.transform.behaviors.is_empty() && still.transform.motion_path.is_none());
    assert_eq!(
        still.transform.position.value,
        original.evaluated(s(2.0)).position
    );
    let tail = timeline.tracks[0].clip_at(s(3.5)).unwrap();
    assert_motion_same(&original, s(2.5), &tail.transform, s(3.5) - tail.start);
    let tail_id = tail.id;
    let at = tail
        .transform
        .evaluated(tail.duration - crate::FrameRate::FPS_30.frame_duration());
    let held = timeline
        .hold_frame(tail_id, crate::Edge::End, s(1.0), crate::FrameRate::FPS_30)
        .unwrap();
    assert_eq!(
        timeline.clip(held).unwrap().transform.position.value,
        at.position
    );
}

#[test]
fn speed_of_range_keeps_a_static_path_continuous_at_both_boundaries() {
    let (mut timeline, id) = animated_media();
    timeline.tracks[0].clips[0].source = ClipSource::Color([255; 4]);
    timeline.tracks[0].clips[0].source_len = None;
    let original = timeline.clip(id).unwrap().transform.clone();
    timeline
        .speed_range(s(1.0), s(3.0), crate::Speed::from_factor(2.0), None, None)
        .unwrap();
    let changed = &timeline.clip(id).unwrap().transform;
    for (before, after) in [(0.5, 0.5), (1.5, 1.25), (2.0, 1.5), (3.5, 2.5)] {
        assert_motion_same(&original, s(before), changed, s(after));
    }
}

#[test]
fn inserting_a_freeze_holds_a_spanning_annotations_motion_clock() {
    let (mut timeline, _) = animated_media();
    let mut overlay = timeline.tracks[0].clips[0].clone();
    overlay.id = crate::ClipId(0);
    overlay.source = ClipSource::Color([255; 4]);
    overlay.source_len = None;
    timeline.tracks.push(crate::Track::new(crate::TrackId(2)));
    let id = timeline.insert_clip(1, overlay).unwrap();
    let original = timeline.clip(id).unwrap().transform.clone();
    timeline.freeze_frame(s(2.0), s(1.0)).unwrap();
    let changed = &timeline.clip(id).unwrap().transform;
    assert_motion_same(&original, s(1.0), changed, s(1.0));
    assert_motion_same(&original, s(2.0), changed, s(2.5));
    assert_motion_same(&original, s(2.5), changed, s(3.5));
}
