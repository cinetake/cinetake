//! Authored asymmetric edges retain their source phase through actual edits.

use ct_model::captions::{Caption, CaptionFade};
use ct_model::{Clip, ClipId, ClipSource, Edge, FrameRate, Group, MediaId, Speed, Time, Timeline};

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

fn fixture() -> (Timeline, ClipId) {
    let mut timeline = Timeline::with_tracks(1);
    let id = timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(1000),
                ClipSource::Media {
                    media: MediaId(1),
                    video_stream: Some(0),
                    audio_stream: None,
                },
                Time::ZERO,
                Some(ms(60_000)),
            ),
        )
        .unwrap();
    timeline
        .captions
        .add(Time::ZERO, ms(1000), "Asymmetric phase".into());
    timeline.captions.cues[0].fade =
        Some(CaptionFade::with_durations(ms(1000), ms(500), ms(100)).unwrap());
    (timeline, id)
}

// This oracle never evaluates the original animation or any source-time mapper.
fn original_phase(time: Time) -> f32 {
    if time < ms(500) {
        time.ticks() as f32 / ms(500).ticks() as f32
    } else if time > ms(900) {
        (ms(1000) - time).ticks() as f32 / ms(100).ticks() as f32
    } else {
        1.0
    }
}

fn sample(cue: &Caption, at: Time, source: Time) {
    let actual = cue.fade.as_ref().unwrap().opacity_at(at - cue.start);
    let expected = original_phase(source);
    assert!(
        (actual - expected).abs() < 0.000_002,
        "at {at:?}, original {source:?}: {actual}, expected {expected}"
    );
}

#[test]
fn asymmetric_trim_split_and_ripple_keep_phase_and_custom_identity() {
    let (mut timeline, id) = fixture();
    timeline.trim_start(id, ms(125)).unwrap();
    sample(&timeline.captions.cues[0], ms(125), ms(125));
    let right = timeline.split(&[id], ms(250)).unwrap();
    assert_eq!(right.len(), 1);
    assert_eq!(timeline.captions.cues.len(), 2);
    for (index, at) in [(0, 150), (1, 250), (1, 350), (1, 950)] {
        sample(&timeline.captions.cues[index], ms(at), ms(at));
    }
    let cue = &timeline.captions.cues[1];
    assert!(
        cue.fade
            .as_ref()
            .unwrap()
            .opacity
            .keyframes
            .iter()
            .any(|key| key.time < Time::ZERO)
    );
    assert_eq!(
        cue.fade.as_ref().unwrap().durations(cue.end - cue.start),
        None
    );
    timeline.delete_range(ms(300), ms(400), None, true).unwrap();
    let cue = timeline
        .captions
        .cues
        .iter()
        .find(|cue| cue.start == ms(250))
        .unwrap();
    for (new, old) in [(275, 275), (300, 400), (350, 450), (850, 950)] {
        sample(cue, ms(new), ms(old));
    }
    sample(cue, ms(300) - Time(1), ms(300) - Time(1));
    timeline.validate().unwrap();
}

#[test]
fn asymmetric_freeze_resize_hold_and_range_speed_keep_both_slopes() {
    let (mut timeline, id) = fixture();
    let still = timeline.freeze_frame(ms(125), ms(300)).unwrap()[0];
    for (new, old) in [(125, 125), (300, 125), (425, 125), (550, 250), (1250, 950)] {
        sample(&timeline.captions.cues[0], ms(new), ms(old));
    }
    timeline.set_still_length(still, ms(200)).unwrap();
    sample(&timeline.captions.cues[0], ms(450), ms(250));
    sample(&timeline.captions.cues[0], ms(1150), ms(950));
    timeline
        .hold_frame(id, Edge::Start, ms(100), FrameRate::FPS_30)
        .unwrap();
    for (new, old) in [(300, 125), (550, 250), (1250, 950)] {
        sample(&timeline.captions.cues[0], ms(new), ms(old));
    }
    timeline
        .speed_range(Time::ZERO, ms(1300), Speed::from_factor(2.0), None, None)
        .unwrap();
    for (new, old) in [(150, 125), (275, 250), (625, 950)] {
        sample(&timeline.captions.cues[0], ms(new), ms(old));
    }
    timeline.validate().unwrap();
}

#[test]
fn asymmetric_clip_speed_and_magnetic_gap_keep_distinct_source_phases() {
    let (mut timeline, id) = fixture();
    let right = timeline.split(&[id], ms(400)).unwrap()[0];
    timeline
        .set_speed(&[id], Speed::from_factor(2.0), None)
        .unwrap();
    for (at, source) in [(100, 200), (200, 400), (250, 450), (750, 950)] {
        let cue = timeline
            .captions
            .cues
            .iter()
            .find(|cue| cue.start <= ms(at) && ms(at) < cue.end)
            .unwrap();
        sample(cue, ms(at), ms(source));
    }
    timeline.move_clips(&[right], ms(100), 0).unwrap();
    timeline.set_magnetic(0, true).unwrap();
    for (at, source) in [(100, 200), (250, 450), (750, 950)] {
        let cue = timeline
            .captions
            .cues
            .iter()
            .find(|cue| cue.start <= ms(at) && ms(at) < cue.end)
            .unwrap();
        sample(cue, ms(at), ms(source));
    }
    timeline.validate().unwrap();
}

#[test]
fn asymmetric_retimed_ungroup_preserves_trimmed_entry_and_short_exit() {
    let (child, _) = fixture();
    let mut parent = Timeline::with_tracks(1);
    let mut wrapper = Clip::new(
        ms(2000),
        ms(425),
        ClipSource::Group(Box::new(Group::new(child))),
        ms(125),
        Some(ms(1000)),
    );
    wrapper.speed = Speed::from_factor(2.0);
    let id = parent.insert_clip(0, wrapper).unwrap();
    parent.ungroup_clip(id).unwrap();
    let cue = &parent.captions.cues[0];
    assert_eq!((cue.start, cue.end), (ms(2000), ms(2425)));
    for (at, source) in [
        (2000, 125),
        (2062, 249),
        (2125, 375),
        (2400, 925),
        (2424, 973),
    ] {
        sample(cue, ms(at), ms(source));
    }
    assert_eq!(
        cue.fade.as_ref().unwrap().durations(cue.end - cue.start),
        None
    );
    parent.validate().unwrap();
}
