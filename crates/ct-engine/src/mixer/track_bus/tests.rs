use super::*;
use ct_audio::dsp::{Ducker, KeyDetector};
use ct_model::audio::Ducking;
use ct_model::{Clip, ClipSource, Group, Time};
use std::cell::Cell;

const RATE: u32 = 48_000;
pub(in crate::mixer) mod fixture;
use fixture::{Fixture, near, render};
mod additional_tests;
mod bounds_tests;
mod controls;

#[test]
fn one_track_has_exact_stereo_gain_and_no_master_lookahead_offset() {
    let fixture = Fixture::new(8_000, |i| {
        if [0, 137, 239, 480, 1024, 7_999].contains(&i) {
            [0.5, -0.25]
        } else {
            [0.0, 0.0]
        }
    });
    let mut project = fixture.project();
    project.timeline.tracks[0].volume = 0.5;
    project.timeline.tracks[0].clips[0].audio.volume.value = 0.5;
    let track = project.timeline.tracks[0].id;
    let mut other = project.timeline.tracks[0].clips[0].clone();
    other.audio.volume.value = 4.0;
    project.timeline.insert_clip(1, other).unwrap();
    let expected: Vec<_> = fixture.source.iter().map(|sample| sample * 0.25).collect();
    for pull in [1, 137, 480, 4096] {
        near(&render(project.clone(), track, 8_000, pull), &expected, 0.0);
    }
}

#[test]
fn selected_ducked_track_observes_the_complete_sidechain_after_gain() {
    let fixture = Fixture::new(12_000, |i| {
        if i < 6_000 {
            [0.25, -0.125]
        } else {
            [0.0625, -0.03125]
        }
    });
    let mut project = fixture.project();
    let settings = Ducking {
        depth_db: 18.0,
        threshold_db: -60.0,
        attack_ms: 8.0,
        release_ms: 40.0,
    };
    project.timeline.tracks[0].volume = 0.5;
    project.timeline.tracks[0].ducking = Some(settings);
    let track = project.timeline.tracks[0].id;
    let other = project.timeline.tracks[0].clips[0].clone();
    project.timeline.insert_clip(1, other).unwrap();
    project.timeline.tracks[1].volume = 2.0;
    let mut detector = KeyDetector::new(RATE);
    let mut ducker = Ducker::new(&settings, RATE);
    let mut expected = Vec::new();
    for frame in fixture.source.as_chunks::<2>().0 {
        let level = detector.next(frame[0] * 2.0, frame[1] * 2.0);
        let gain = ducker.next(level);
        expected.extend([frame[0] * 0.5 * gain, frame[1] * 0.5 * gain]);
    }
    assert!(
        expected[4_000] < fixture.source[4_000] * 0.15,
        "sidechain must actually attenuate"
    );
    for pull in [137, 480, 4096] {
        near(
            &render(project.clone(), track, 12_000, pull),
            &expected,
            0.0,
        );
    }
}

#[test]
fn pre_master_bus_is_not_clipped_and_tap_does_not_change_the_sum() {
    let fixture = Fixture::new(8_000, |_| [0.75, -0.25]);
    let mut project = fixture.project();
    project.timeline.tracks[0].volume = 4.0;
    let track = project.timeline.tracks[0].id;
    project
        .timeline
        .insert_clip(1, project.timeline.tracks[0].clips[0].clone())
        .unwrap();
    let project = Arc::new(project);
    let mut plain = OfflineMixer::new(project.clone(), RATE);
    let mut observed = OfflineMixer::new(project.clone(), RATE);
    let mut tap = vec![99.0; 480 * 2];
    let mut sum = vec![0.0; tap.len()];
    let mut expected = vec![0.0; tap.len()];
    for start in (0..7_680).step_by(480) {
        plain.mix_controlled(start, &mut expected, &RenderControl::never());
        observed.mix_with_track_tap(
            start,
            &mut sum,
            &RenderControl::never(),
            Some(TrackTap {
                target: track,
                output: &mut tap,
            }),
        );
        near(&sum, &expected, 0.0);
        near(&tap, &[3.0, -1.0].repeat(480), 0.0);
        near(&sum, &[3.75, -1.25].repeat(480), 0.0);
    }
    let mut audible = vec![0.0; 480 * 2];
    OfflineMixer::new(project, RATE).render(Time::ZERO, &mut audible);
    assert!(audible.iter().all(|value| value.abs() <= 1.0));
    assert!(audible.iter().any(|value| value.abs() > 0.9));
}

#[test]
fn nested_group_gain_fade_and_speed_use_the_same_real_source_processing() {
    let fixture = Fixture::new(16_000, |i| [0.125 + (i % 97) as f32 / 1024.0, -0.0625]);
    let mut child = fixture.project();
    child.timeline.tracks[0].volume = 0.5;
    child.timeline.tracks[0].clips[0].audio.effects.compressor =
        Some(ct_model::audio::Compressor {
            threshold_db: -24.0,
            ratio: 3.0,
            attack_ms: 2.0,
            release_ms: 50.0,
            makeup_db: 0.0,
            knee_db: 0.0,
        });
    let length = child.timeline.end();
    let mut parent = child.clone();
    parent.timeline = Project::default().timeline;
    let mut wrapper = Clip::new(
        Time::ZERO,
        length,
        ClipSource::Group(Box::new(Group::new(child.timeline))),
        Time::ZERO,
        Some(length),
    );
    wrapper.speed = ct_model::Speed::from_factor(2.0);
    wrapper.duration = length / 2;
    wrapper.audio.keep_pitch = false;
    wrapper.audio.volume.value = 0.5;
    wrapper.audio.fade_in = Time::from_millis(20);
    parent.timeline.insert_clip(0, wrapper).unwrap();
    parent.timeline.tracks[0].volume = 0.5;
    let track = parent.timeline.tracks[0].id;
    let mut expected = vec![0.0; 8_000 * 2];
    OfflineMixer::new(Arc::new(parent.clone()), RATE).mix(0, &mut expected);
    assert!(expected.iter().any(|sample| sample.abs() > 0.005));
    for pull in [137, 480, 4096] {
        near(
            &render(parent.clone(), track, 8_000, pull),
            &expected,
            0.000_003,
        );
    }
}
