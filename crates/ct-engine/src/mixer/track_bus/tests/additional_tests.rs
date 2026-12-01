//! Additional routing and interruption oracles; use as a child of track_bus::tests.
use super::*;
use crate::mixer::SOURCES_OPENED;

#[test]
fn each_ducked_tap_preserves_the_complete_independently_computed_sum() {
    let fixture = Fixture::new(12_000, |i| {
        if i < 6_000 {
            [0.25, -0.125]
        } else {
            [0.0625, -0.03125]
        }
    });
    let mut project = fixture.project();
    project.timeline.add_track(2);
    let clip = project.timeline.tracks[0].clips[0].clone();
    project.timeline.insert_clip(1, clip.clone()).unwrap();
    project.timeline.insert_clip(2, clip).unwrap();
    let settings = [
        Ducking {
            depth_db: 18.0,
            threshold_db: -60.0,
            attack_ms: 8.0,
            release_ms: 40.0,
        },
        Ducking {
            depth_db: 6.0,
            threshold_db: -50.0,
            attack_ms: 20.0,
            release_ms: 80.0,
        },
    ];
    for (index, volume) in [0.5, 1.25, 2.0].into_iter().enumerate() {
        project.timeline.tracks[index].volume = volume;
        project.timeline.tracks[index].ducking = settings.get(index).copied();
    }
    let mut detector = KeyDetector::new(RATE);
    let mut duckers = settings.map(|settings| Ducker::new(&settings, RATE));
    let mut contributions: [Vec<f32>; 3] = std::array::from_fn(|_| Vec::new());
    let mut expected_sum = Vec::new();
    for frame in fixture.source.as_chunks::<2>().0 {
        let key = [frame[0] * 2.0, frame[1] * 2.0];
        let level = detector.next(key[0], key[1]);
        let gains = [duckers[0].next(level), duckers[1].next(level)];
        let first = [frame[0] * 0.5 * gains[0], frame[1] * 0.5 * gains[0]];
        let second = [frame[0] * 1.25 * gains[1], frame[1] * 1.25 * gains[1]];
        contributions[0].extend(first);
        contributions[1].extend(second);
        contributions[2].extend(key);
        expected_sum.extend([first[0] + second[0] + key[0], first[1] + second[1] + key[1]]);
    }
    assert!(contributions[0][4_000] < fixture.source[4_000] * 0.15);
    assert!(contributions[1][4_000] > contributions[0][4_000] * 4.0);
    let project = Arc::new(project);
    for (selected, expected_tap) in contributions.iter().enumerate() {
        let track = project.timeline.tracks[selected].id;
        let mut tapped = OfflineMixer::new(project.clone(), RATE);
        let mut plain = OfflineMixer::new(project.clone(), RATE);
        for start in (0..12_000).step_by(137) {
            let end = (start + 137).min(12_000);
            let samples = start * 2..end * 2;
            let mut sum = vec![99.0; samples.len()];
            let mut tap = vec![99.0; samples.len()];
            let mut ordinary = vec![99.0; samples.len()];
            tapped.mix_with_track_tap(
                start as i64,
                &mut sum,
                &RenderControl::never(),
                Some(TrackTap {
                    target: track,
                    output: &mut tap,
                }),
            );
            plain.mix_controlled(start as i64, &mut ordinary, &RenderControl::never());
            near(&sum, &expected_sum[samples.clone()], 0.0);
            near(&ordinary, &expected_sum[samples.clone()], 0.0);
            near(&tap, &expected_tap[samples], 0.0);
        }
    }
}

#[test]
fn cancellation_discards_an_already_written_tap_and_resets_real_ducking_history() {
    let fixture = Fixture::new(19_200, |_| [0.25, -0.125]);
    let mut project = fixture.project();
    project.timeline.add_track(2);
    let clip = project.timeline.tracks[0].clips[0].clone();
    project.timeline.insert_clip(1, clip.clone()).unwrap();
    project.timeline.tracks[1].ducking = Some(Ducking {
        depth_db: 18.0,
        threshold_db: -60.0,
        attack_ms: 8.0,
        release_ms: 40.0,
    });
    let mut delayed = clip;
    delayed.start = Time::from_samples(9_600, RATE);
    delayed.duration = Time::from_samples(9_600, RATE);
    project.timeline.insert_clip(2, delayed).unwrap();
    let selected = project.timeline.tracks[0].id;
    let ducked = project.timeline.tracks[1].id;
    let mut bus = TrackBusMixer::new(Arc::new(project), RATE, selected).unwrap();
    let mut prefix = vec![99.0; 9_600 * 2];
    bus.render_interruptible(0, &mut prefix, || false).unwrap();
    near(&prefix, &fixture.source[..9_600 * 2], 0.0);
    assert!(bus.mixer.duckers[&ducked].gain_db() < -10.0);
    assert!(bus.mixer.key_detector.clone().next(0.0, 0.0) > -30.0);
    let opened = SOURCES_OPENED.get();
    let mut provisional = vec![99.0; 480 * 2];
    // Track zero has been copied to the tap before the newly active third source
    // opens. Cancel there, rather than at an arbitrary decoder polling count.
    assert_eq!(
        bus.render_interruptible(9_600, &mut provisional, || {
            SOURCES_OPENED.get() > opened
        }),
        Err(TrackBusError::Interrupted)
    );
    assert_eq!(SOURCES_OPENED.get(), opened + 1);
    assert!(provisional.iter().all(|sample| *sample == 0.0));
    assert!(bus.sum.iter().all(|sample| *sample == 0.0));
    assert!(bus.mixer.voices.is_empty() && bus.mixer.duckers.is_empty());
    assert_eq!(bus.mixer.key_detector.clone().next(0.0, 0.0), -200.0);
    assert_eq!(bus.position(), 0);
    let mut restarted = vec![99.0; 480 * 2];
    bus.render_interruptible(0, &mut restarted, || false)
        .unwrap();
    near(&restarted, &fixture.source[..480 * 2], 0.0);
}

#[test]
fn a_non_finite_source_sample_plays_as_silence_and_compression_and_ducking_go_on() {
    // A corrupt 32-bit float source: one infinite sample in a tone. The ducked music
    // plays the same file; the compressed key track plays it too.
    let source = |bad: f32| {
        Fixture::new(24_000, move |i| {
            let tone = 0.25 * (i as f32 * 0.05).sin();
            if i == 1_000 {
                [bad, tone]
            } else {
                [tone, -tone]
            }
        })
    };
    let render_with = |fixture: &Fixture| {
        let mut project = fixture.project();
        let mut key = project.timeline.tracks[0].clips[0].clone();
        key.audio.effects.compressor = Some(ct_model::audio::Compressor::default());
        project.timeline.insert_clip(1, key).unwrap();
        project.timeline.tracks[0].ducking = Some(Ducking {
            depth_db: 18.0,
            threshold_db: -60.0,
            attack_ms: 8.0,
            release_ms: 40.0,
        });
        let ducked = project.timeline.tracks[0].id;
        render(project, ducked, 24_000, 480)
    };
    let silent = render_with(&source(0.0));
    for bad in [f32::INFINITY, f32::NAN] {
        let output = render_with(&source(bad));
        assert!(output.iter().all(|sample| sample.is_finite()), "{bad}");
        near(&output, &silent, 0.0);
    }
    // And the music stays lowered under the key track long after that sample.
    let tone = source(0.0);
    let rms = |samples: &[f32]| {
        (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
    };
    let late = 20_000 * 2..24_000 * 2;
    assert!(rms(&silent[late.clone()]) < 0.25 * rms(&tone.source[late]));
}
