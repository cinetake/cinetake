use super::*;
use crate::{Animatable, Clip, ClipSource, Edge, FrameRate, Group, Keyframe, Speed, Timeline};

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

fn cue(start: i64, end: i64) -> CaptionTrack {
    let mut track = CaptionTrack::default();
    track.add(ms(start), ms(end), "Complete caption".into());
    track.cues[0].typewriter = Some(CaptionTypewriter {
        reveal: CaptionFade {
            opacity: Animatable {
                value: 0.0,
                keyframes: vec![
                    Keyframe {
                        time: Time::ZERO,
                        value: 0.0,
                        easing: crate::Easing::Linear,
                    },
                    Keyframe {
                        time: ms(end - start),
                        value: 1.0,
                        easing: crate::Easing::Linear,
                    },
                ],
            },
        },
    });
    track
}

fn progress(cue: &Caption, absolute: Time) -> f32 {
    cue.typewriter
        .as_ref()
        .unwrap()
        .progress_at(absolute - cue.start)
}

fn near(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 0.000_002,
        "{actual} != {expected}"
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
fn split_trim_ripple_and_insert_keep_reveal_phase_and_full_text() {
    let original = cue(1000, 2000);
    let mut split = original.clone();
    split.split_at(ms(1250));
    assert_eq!(split.cues.len(), 2);
    near(progress(&split.cues[1], ms(1250)), 0.25);
    near(progress(&split.cues[1], ms(1500)), 0.5);
    assert!(
        split.cues[1]
            .typewriter
            .as_ref()
            .unwrap()
            .reveal
            .opacity
            .keyframes[0]
            .time
            < Time::ZERO
    );
    let mut cut = original.clone();
    cut.delete_range(ms(1200), ms(1400), false);
    assert_eq!(cut.cues.len(), 2);
    near(progress(&cut.cues[1], ms(1500)), 0.5);
    let mut ripple = original.clone();
    ripple.delete_range(ms(1200), ms(1400), true);
    near(
        progress(&ripple.cues[0], ms(1200) - Time(1)),
        progress(&original.cues[0], ms(1200) - Time(1)),
    );
    near(progress(&ripple.cues[0], ms(1200)), 0.4);
    near(progress(&ripple.cues[0], ms(1500)), 0.7);
    let mut held = original;
    held.shift_from(ms(1250), ms(500));
    near(progress(&held.cues[0], ms(1500)), 0.25);
    near(progress(&held.cues[0], ms(1800)), 0.3);
    held.shift_from(ms(1750), -ms(250));
    near(progress(&held.cues[0], ms(1500)), 0.25);
    near(progress(&held.cues[0], ms(1550)), 0.3);
    for track in [&split, &cut, &ripple, &held] {
        track.validate().unwrap();
        assert!(
            track
                .cues
                .iter()
                .all(|cue| cue.text == "Complete caption" && cue.fade.is_none())
        );
    }
}

#[test]
fn piecewise_speed_and_a_second_retime_preserve_reveal_and_hold_jumps() {
    let mut tl = Timeline::with_tracks(1);
    tl.insert_clip(0, media(0, 1000)).unwrap();
    tl.captions = cue(0, 1000);
    tl.speed_range(ms(40), ms(160), Speed::from_factor(2.0), None, None)
        .unwrap();
    for (new, old) in [
        (20, 20),
        (40, 40),
        (70, 100),
        (100, 160),
        (120, 180),
        (890, 950),
    ] {
        near(progress(&tl.captions.cues[0], ms(new)), old as f32 / 1000.0);
    }
    tl.delete_range(ms(50), ms(125), None, true).unwrap();
    let cut = tl.captions.cues[0].clone();
    tl.speed_range(Time::ZERO, ms(865), Speed::from_factor(2.0), None, None)
        .unwrap();
    for t in [ms(5), ms(20), ms(25) - Time(1), ms(25), ms(50), ms(400)] {
        near(progress(&tl.captions.cues[0], t), progress(&cut, t * 2));
    }
    tl.validate().unwrap();
}

#[test]
fn actual_freeze_resize_hold_and_undo_keep_both_visual_curves() {
    let mut project = crate::Project::default();
    let clip = project.timeline.insert_clip(0, media(0, 1000)).unwrap();
    project.timeline.captions = cue(0, 1000);
    project.timeline.captions.cues[0].fade = Some(CaptionFade::preset(ms(1000)));
    let original = project.clone();
    let mut editor = crate::Editor::new(project);
    editor
        .apply("Freeze", |p| {
            let still = p.timeline.freeze_frame(ms(100), ms(500))?[0];
            p.timeline.set_still_length(still, ms(250))?;
            p.timeline
                .hold_frame(clip, Edge::Start, ms(200), FrameRate::FPS_30)
        })
        .unwrap();
    let changed = editor.project().clone();
    let cue = &changed.timeline.captions.cues[0];
    near(progress(cue, ms(600)), 0.15);
    near(
        cue.fade.as_ref().unwrap().opacity_at(ms(600) - cue.start),
        0.75,
    );
    changed.timeline.validate().unwrap();
    assert!(editor.undo());
    assert_eq!(editor.project(), &original);
    assert!(!editor.can_undo());
    assert!(editor.redo());
    assert_eq!(editor.project(), &changed);
}

#[test]
fn typewriter_only_follow_joins_contiguous_parts_and_keeps_overlap_phases() {
    let mut tl = Timeline::with_tracks(1);
    let first = tl.insert_clip(0, media(0, 400)).unwrap();
    tl.insert_clip(0, media(400, 600)).unwrap();
    tl.captions = cue(0, 1000);
    tl.set_speed(&[first], Speed::from_factor(2.0), None)
        .unwrap();
    assert_eq!(tl.captions.cues.len(), 1);
    near(progress(&tl.captions.cues[0], ms(100)), 0.2);
    near(progress(&tl.captions.cues[0], ms(300)), 0.5);
    let mut packed = Timeline::with_tracks(1);
    packed.insert_clip(0, media(0, 100)).unwrap();
    packed.insert_clip(0, media(200, 200)).unwrap();
    packed.captions = cue(0, 400);
    packed.set_magnetic(0, true).unwrap();
    assert_eq!(packed.captions.cues.len(), 1);
    near(progress(&packed.captions.cues[0], ms(100)), 0.5);
    let mut before = Timeline::with_tracks(2);
    before.insert_clip(0, media(0, 100)).unwrap();
    let second = before.insert_clip(0, media(100, 100)).unwrap();
    let mut after = before.clone();
    after.move_clips(&[second], -ms(50), 1).unwrap();
    let mut animated = cue(0, 200);
    animated.follow_clips(&before.tracks, &after.tracks);
    assert_eq!(animated.cues.len(), 2);
    near(progress(&animated.cues[0], ms(75)), 0.375);
    near(progress(&animated.cues[1], ms(75)), 0.625);
    for track in [&tl.captions, &packed.captions, &animated] {
        track.validate().unwrap();
    }
}

#[test]
fn trim_move_extract_group_and_trimmed_retimed_ungroup_preserve_phase() {
    let mut child = Timeline::with_tracks(1);
    let id = child.insert_clip(0, media(0, 1000)).unwrap();
    child.captions = cue(0, 1000);
    child.trim_start(id, ms(75)).unwrap();
    child.move_clips(&[id], ms(1000), 0).unwrap();
    near(progress(&child.captions.cues[0], ms(1150)), 0.15);
    let extracted = child.extract_composition(&[id]).unwrap();
    near(
        progress(&extracted.timeline.captions.cues[0], Time::ZERO),
        0.075,
    );
    let grouped = child.group_clips(&[id]).unwrap();
    let copied = child.copy_clips(&[grouped]);
    assert_eq!(
        copied.clips[0].1.source,
        child.clip(grouped).unwrap().source
    );
    let ClipSource::Group(copied_group) = &copied.clips[0].1.source else {
        panic!("copied group")
    };
    near(
        progress(&copied_group.timeline.captions.cues[0], Time::ZERO),
        0.075,
    );
    child.ungroup_clip(grouped).unwrap();
    near(progress(&child.captions.cues[0], ms(1150)), 0.15);
    let mut source = Timeline::with_tracks(1);
    source.insert_clip(0, media(0, 1000)).unwrap();
    source.captions = cue(0, 1000);
    let mut parent = Timeline::with_tracks(1);
    let mut wrapper = Clip::new(
        ms(1000),
        ms(400),
        ClipSource::Group(Box::new(Group::new(source))),
        ms(100),
        Some(ms(1000)),
    );
    wrapper.speed = Speed::from_factor(2.0);
    let id = parent.insert_clip(0, wrapper).unwrap();
    parent.ungroup_clip(id).unwrap();
    assert_eq!(
        (parent.captions.cues[0].start, parent.captions.cues[0].end),
        (ms(1000), ms(1400))
    );
    near(progress(&parent.captions.cues[0], ms(1000)), 0.1);
    near(progress(&parent.captions.cues[0], ms(1100)), 0.3);
    near(progress(&parent.captions.cues[0], ms(1390)), 0.88);
    child.validate().unwrap();
    parent.validate().unwrap();
}
