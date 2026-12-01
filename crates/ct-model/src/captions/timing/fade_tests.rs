use super::*;
use crate::animation::{Animatable, Easing, Keyframe};
use crate::{Clip, ClipSource, Edge, FrameRate, Group, Speed, Timeline};

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

fn cue(start: i64, end: i64) -> CaptionTrack {
    let mut track = CaptionTrack::default();
    let id = track.add(ms(start), ms(end), "phase".into());
    track.cue_mut(id).unwrap().fade = Some(CaptionFade::preset(ms(end - start)));
    track
}

fn linear(track: &mut CaptionTrack) {
    for cue in &mut track.cues {
        cue.fade = Some(CaptionFade {
            opacity: Animatable {
                value: 0.0,
                keyframes: vec![
                    Keyframe {
                        time: Time::ZERO,
                        value: 0.0,
                        easing: Easing::Linear,
                    },
                    Keyframe {
                        time: cue.end - cue.start,
                        value: 1.0,
                        easing: Easing::Linear,
                    },
                ],
            },
        });
    }
}

fn opacity(cue: &Caption, absolute: Time) -> f32 {
    cue.fade.as_ref().unwrap().opacity_at(absolute - cue.start)
}

fn near(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 0.000_002,
        "opacity {actual}, expected {expected}"
    );
}

fn media(start: i64, duration: i64) -> Clip {
    Clip::new(
        ms(start),
        ms(duration),
        ClipSource::Media {
            media: crate::MediaId(1),
            video_stream: Some(0),
            audio_stream: None,
        },
        Time::ZERO,
        Some(ms(60_000)),
    )
}

#[test]
fn split_preserves_entry_phase_and_retains_negative_keys() {
    let mut track = cue(1000, 2000);
    track.split_at(ms(1075));
    assert_eq!(track.cues.len(), 2);
    near(opacity(&track.cues[0], ms(1050)), 0.25);
    near(opacity(&track.cues[1], ms(1075)), 0.375);
    near(opacity(&track.cues[1], ms(1150)), 0.75);
    near(opacity(&track.cues[1], ms(1950)), 0.25);
    assert!(
        track.cues[1]
            .fade
            .as_ref()
            .unwrap()
            .opacity
            .keyframes
            .iter()
            .any(|k| k.time < Time::ZERO)
    );
    track.validate().unwrap();
}

#[test]
fn non_ripple_delete_keeps_the_original_right_phase() {
    let mut track = cue(0, 1000);
    track.delete_range(ms(50), ms(125), false);
    assert_eq!(track.cues.len(), 2);
    near(opacity(&track.cues[0], ms(25)), 0.125);
    near(opacity(&track.cues[1], ms(125)), 0.625);
    near(opacity(&track.cues[1], ms(175)), 0.875);
}

#[test]
fn ripple_cut_inside_keyless_entry_is_exact_up_to_the_preceding_tick() {
    let mut track = cue(1000, 2000);
    let original = track.cues[0].clone();
    track.delete_range(ms(1050), ms(1125), true);
    let cut = &track.cues[0];
    assert_eq!((cut.start, cut.end), (ms(1000), ms(1925)));
    for t in [ms(1000), ms(1025), ms(1050) - Time(2), ms(1050) - Time(1)] {
        near(opacity(cut, t), opacity(&original, t));
    }
    for t in [ms(1050), ms(1075), ms(1125), ms(1900)] {
        near(opacity(cut, t), opacity(&original, t + ms(75)));
    }
    cut.fade.as_ref().unwrap().validate().unwrap();
}

#[test]
fn hold_insert_and_shrink_preserve_sampled_entry_phase() {
    let mut track = cue(1000, 2000);
    track.shift_from(ms(1075), ms(500));
    let held = &track.cues[0];
    for t in [ms(1075), ms(1200), ms(1575) - Time(1), ms(1575)] {
        near(opacity(held, t), 0.375);
    }
    near(opacity(held, ms(1650)), 0.75);
    track.shift_from(ms(1575), -ms(250));
    near(opacity(&track.cues[0], ms(1325)), 0.375);
    near(opacity(&track.cues[0], ms(1400)), 0.75);
    track.validate().unwrap();
}

#[test]
fn range_speed_adds_breakpoints_inside_the_linear_entry() {
    let mut tl = Timeline::with_tracks(1);
    tl.insert_clip(0, media(0, 1000)).unwrap();
    tl.captions = cue(0, 1000);
    tl.speed_range(ms(40), ms(160), Speed::from_factor(2.0), None, None)
        .unwrap();
    let c = &tl.captions.cues[0];
    // The old 40..160 ms maps to 40..100 ms; neither boundary was a preset knot.
    for (new, old) in [
        (20, 20),
        (40, 40),
        (70, 100),
        (100, 160),
        (120, 180),
        (890, 950),
    ] {
        let expected = if old < 200 {
            old as f32 / 200.0
        } else {
            (1000 - old) as f32 / 200.0
        };
        near(opacity(c, ms(new)), expected);
    }
    tl.validate().unwrap();
}

#[test]
fn actual_freeze_resize_and_hold_do_not_restart_caption_fade() {
    let mut tl = Timeline::with_tracks(1);
    let clip = tl.insert_clip(0, media(0, 1000)).unwrap();
    tl.captions = cue(0, 1000);
    let still = tl.freeze_frame(ms(100), ms(500)).unwrap()[0];
    near(opacity(&tl.captions.cues[0], ms(350)), 0.5);
    near(opacity(&tl.captions.cues[0], ms(650)), 0.75);
    tl.set_still_length(still, ms(250)).unwrap();
    near(opacity(&tl.captions.cues[0], ms(250)), 0.5);
    near(opacity(&tl.captions.cues[0], ms(400)), 0.75);
    tl.hold_frame(clip, Edge::Start, ms(200), FrameRate::FPS_30)
        .unwrap();
    near(opacity(&tl.captions.cues[0], ms(600)), 0.75);
    tl.validate().unwrap();
}

#[test]
fn adjacent_clip_speed_parts_keep_both_source_slopes() {
    let mut tl = Timeline::with_tracks(1);
    let first = tl.insert_clip(0, media(0, 400)).unwrap();
    tl.insert_clip(0, media(400, 600)).unwrap();
    tl.captions = cue(0, 1000);
    linear(&mut tl.captions);
    tl.set_speed(&[first], Speed::from_factor(2.0), None)
        .unwrap();
    assert_eq!(tl.captions.cues.len(), 1);
    let c = &tl.captions.cues[0];
    assert_eq!(c.end, ms(800));
    near(opacity(c, ms(100)), 0.2);
    near(opacity(c, ms(200)), 0.4);
    near(opacity(c, ms(300)), 0.5);
    near(opacity(c, ms(700)), 0.9);
    tl.validate().unwrap();
}

#[test]
fn packing_a_gap_joins_distinct_phases_at_one_tick() {
    let mut tl = Timeline::with_tracks(1);
    tl.insert_clip(0, media(0, 100)).unwrap();
    tl.insert_clip(0, media(200, 200)).unwrap();
    tl.captions = cue(0, 400);
    linear(&mut tl.captions);
    let original = tl.captions.cues[0].clone();
    tl.set_magnetic(0, true).unwrap();
    assert_eq!(tl.captions.cues.len(), 1);
    let c = &tl.captions.cues[0];
    near(
        opacity(c, ms(100) - Time(1)),
        opacity(&original, ms(100) - Time(1)),
    );
    near(opacity(c, ms(100)), 0.5);
    near(opacity(c, ms(150)), 0.625);
    tl.validate().unwrap();
}

#[test]
fn overlapping_animated_portions_keep_their_clocks_but_static_union_is_unchanged() {
    let mut before = Timeline::with_tracks(2);
    let first = before.insert_clip(0, media(0, 100)).unwrap();
    let second = before.insert_clip(0, media(100, 100)).unwrap();
    let mut after = before.clone();
    after.move_clips(&[second], -ms(50), 1).unwrap();
    let mut animated = cue(0, 200);
    linear(&mut animated);
    let mut plain = animated.clone();
    plain.cues[0].fade = None;
    animated.follow_clips(&before.tracks, &after.tracks);
    plain.follow_clips(&before.tracks, &after.tracks);
    assert_eq!(animated.cues.len(), 2);
    near(opacity(&animated.cues[0], ms(75)), 0.375);
    near(opacity(&animated.cues[1], ms(75)), 0.625);
    assert_eq!(
        animated.cues.iter().map(|c| c.id).collect::<Vec<_>>(),
        [CaptionId(1), CaptionId(2)]
    );
    assert_eq!(plain.cues.len(), 1);
    assert_eq!(
        (plain.cues[0].id, plain.cues[0].start, plain.cues[0].end),
        (CaptionId(1), Time::ZERO, ms(150))
    );
    assert!(after.clip(first).is_some());
}

#[test]
fn trimming_and_moving_a_media_portion_keep_negative_phase_keys() {
    let mut tl = Timeline::with_tracks(1);
    let id = tl.insert_clip(0, media(0, 1000)).unwrap();
    tl.captions = cue(0, 1000);
    tl.trim_start(id, ms(75)).unwrap();
    near(opacity(&tl.captions.cues[0], ms(75)), 0.375);
    tl.move_clips(&[id], ms(1000), 0).unwrap();
    near(opacity(&tl.captions.cues[0], ms(1075)), 0.375);
    near(opacity(&tl.captions.cues[0], ms(1150)), 0.75);
    assert!(
        tl.captions.cues[0]
            .fade
            .as_ref()
            .unwrap()
            .opacity
            .keyframes
            .iter()
            .any(|k| k.time < Time::ZERO)
    );
    tl.validate().unwrap();
}

#[test]
fn group_and_extract_clipped_cues_keep_the_original_local_phase() {
    let mut tl = Timeline::with_tracks(1);
    let id = tl.insert_clip(0, media(75, 850)).unwrap();
    tl.captions = cue(0, 1000);
    let extracted = tl.extract_composition(&[id]).unwrap();
    near(
        opacity(&extracted.timeline.captions.cues[0], Time::ZERO),
        0.375,
    );
    near(opacity(&extracted.timeline.captions.cues[0], ms(75)), 0.75);
    let wrapper = tl.group_clips(&[id]).unwrap();
    let ClipSource::Group(group) = &tl.clip(wrapper).unwrap().source else {
        panic!("group")
    };
    near(opacity(&group.timeline.captions.cues[0], Time::ZERO), 0.375);
    near(opacity(&group.timeline.captions.cues[0], ms(75)), 0.75);
    tl.ungroup_clip(wrapper).unwrap();
    let c = tl.captions.cues.iter().find(|c| c.start == ms(75)).unwrap();
    near(opacity(c, ms(150)), 0.75);
    tl.validate().unwrap();
}

#[test]
fn trimmed_retimed_ungroup_preserves_nested_source_opacity() {
    let mut child = Timeline::with_tracks(1);
    child.insert_clip(0, media(0, 1000)).unwrap();
    child.captions = cue(0, 1000);
    let original = child.captions.cues[0].clone();
    let mut parent = Timeline::with_tracks(1);
    let mut wrapper = Clip::new(
        ms(1000),
        ms(400),
        ClipSource::Group(Box::new(Group::new(child))),
        ms(100),
        Some(ms(1000)),
    );
    wrapper.speed = Speed::from_factor(2.0);
    let id = parent.insert_clip(0, wrapper).unwrap();
    let wrapper = parent.clip(id).unwrap().clone();
    parent.ungroup_clip(id).unwrap();
    let c = &parent.captions.cues[0];
    assert_eq!((c.start, c.end), (ms(1000), ms(1400)));
    for t in [ms(1000), ms(1025), ms(1050), ms(1250), ms(1390)] {
        near(opacity(c, t), opacity(&original, wrapper.source_time(t)));
    }
    parent.validate().unwrap();
}

#[test]
fn frozen_group_rejection_and_animated_edit_undo_remain_atomic() {
    let mut child = Timeline::with_tracks(1);
    child.insert_clip(0, media(0, 1000)).unwrap();
    child.captions = cue(0, 1000);
    let mut parent = Timeline::with_tracks(1);
    let mut wrapper = Clip::new(
        Time::ZERO,
        ms(500),
        ClipSource::Group(Box::new(Group::new(child))),
        ms(100),
        Some(ms(1000)),
    );
    wrapper.speed = Speed::STILL;
    let id = parent.insert_clip(0, wrapper).unwrap();
    let original = parent.clone();
    assert!(parent.ungroup_clip(id).is_err());
    assert_eq!(parent, original);
    let mut project = crate::Project::default();
    project.timeline.insert_clip(0, media(0, 1000)).unwrap();
    project.timeline.captions = cue(0, 1000);
    let original = project.clone();
    let mut editor = crate::Editor::new(project);
    editor
        .apply("Delete", |p| {
            p.timeline.delete_range(ms(50), ms(125), None, true)
        })
        .unwrap();
    near(
        opacity(&editor.project().timeline.captions.cues[0], ms(50)),
        0.625,
    );
    let changed = editor.project().clone();
    assert!(editor.undo());
    assert_eq!(editor.project(), &original);
    assert!(!editor.can_undo());
    assert!(editor.redo());
    assert_eq!(editor.project(), &changed);
}

mod retime;
