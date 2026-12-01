//! Exact MEDIA loudness/peak measurements stay private to one checked job.
use super::*;
use ct_model::Speed;
use ct_model::audio::{AudioEffects, Leveling, NoiseRemoval, Normalize};

fn effects(mode: u8) -> AudioEffects {
    AudioEffects {
        normalize: (mode != 1).then_some(Normalize { peak_db: -6.0 }),
        leveling: (mode != 0).then_some(Leveling { target_lufs: -18.0 }),
        noise_removal: (mode == 2).then_some(NoiseRemoval { amount: 0.5 }),
        ..Default::default()
    }
}

fn measured_normal(project: Arc<Project>, frames: usize) -> Vec<f32> {
    let mut mixer = OfflineMixer::new(project, RATE).with_analysis(AudioAnalysis::new());
    let mut out = vec![0.0; frames * 2];
    for (index, block) in out.chunks_mut(480 * 2).enumerate() {
        mixer.render(Time::from_samples((index * 480) as i64, RATE), block);
    }
    out
}

#[test]
fn media_normalize_level_noise_trim_speed_and_nested_leaf_match_fresh_normal_measurement() {
    let fixture = Fixture::new(144_000, |frame| {
        let signal = (frame as f32 * 0.05).sin() * 0.08;
        [signal, -signal * 0.75]
    });
    for mode in 0..3 {
        let mut project = fixture.project();
        let clip = &mut project.timeline.tracks[0].clips[0];
        clip.source_in = Time::from_samples(4800, RATE);
        clip.duration = Time::from_samples(48_000, RATE);
        clip.speed = Speed::from_factor(2.0);
        clip.audio.effects = effects(mode);
        let project = Arc::new(if mode == 2 { nested(project) } else { project });
        near(
            &checked(project.clone(), 48_000, 480),
            &measured_normal(project, 48_000),
            0.0,
        );
    }
    // A 300 ms leveled part (a word kept between two cuts) has no loudness of its own:
    // both mixers level it like the audio around it, not at 0 dB.
    let part = 14_400;
    for mode in 1..3 {
        let mut project = fixture.project();
        let clip = &mut project.timeline.tracks[0].clips[0];
        clip.source_in = Time::from_samples(48_000, RATE);
        clip.duration = Time::from_samples(part as i64, RATE);
        clip.audio.effects = effects(mode);
        let project = Arc::new(if mode == 2 { nested(project) } else { project });
        let normal = measured_normal(project.clone(), part);
        near(&checked(project, part, 480), &normal, 0.0);
        if mode == 1 {
            // About -24 LUFS leveled to -18: some 6 dB up.
            let peak = |samples: &[f32]| samples.iter().fold(0.0f32, |p, s| p.max(s.abs()));
            let source = &fixture.source[48_000 * 2..(48_000 + part) * 2];
            let gain = peak(&normal) / peak(source);
            assert!(gain > 1.5 && gain < 3.0, "{gain}");
        }
    }
}

#[test]
fn adjacent_retimed_normalized_parts_use_checked_neighbor_gains_without_global_cache() {
    let fixture = Fixture::new(144_000, |frame| {
        let amplitude = if frame < 48_000 { 0.04 } else { 0.12 };
        [(frame as f32 * 0.04).sin() * amplitude; 2]
    });
    let mut project = fixture.project();
    let first = &mut project.timeline.tracks[0].clips[0];
    first.duration = Time::from_samples(24_000, RATE);
    first.speed = Speed::from_factor(2.0);
    first.audio.effects = effects(0);
    let mut second = first.clone();
    second.start = first.end();
    second.source_in = Time::from_samples(48_000, RATE);
    second.speed = Speed::from_factor(1.5);
    second.duration = Time::from_samples(32_000, RATE);
    second.audio.effects.normalize = Some(Normalize { peak_db: -12.0 });
    project.timeline.insert_clip(0, second).unwrap();
    let project = Arc::new(project);
    near(
        &checked(project.clone(), 56_000, 480),
        &measured_normal(project, 56_000),
        0.0,
    );
}

#[test]
fn measurement_errors_cancel_and_shared_budget_poison_the_job_without_partial_output() {
    let fixture = Fixture::new(96_000, |frame| {
        [if frame == 1000 { f32::NAN } else { 0.08 }; 2]
    });
    let mut project = fixture.project();
    let clip = &mut project.timeline.tracks[0].clips[0];
    clip.source_in = Time::from_samples(4800, RATE);
    clip.duration = Time::from_samples(48_000, RATE);
    clip.audio.effects = effects(0);
    let mut mixer = CheckedMixer::new(Arc::new(nested(project))).unwrap();
    let mut out = [7.0; 960];
    assert_eq!(
        mixer.render_interruptible(0, &mut out, || false),
        Err(CheckedMixError::NonFinite("loudness measurement"))
    );
    assert_eq!(out, [0.0; 960]);
    assert!(mixer.render_interruptible(0, &mut out, || false).is_err());
    assert_eq!(mixer.position(), 0);

    let fixture = Fixture::new(96_000, |frame| [(frame as f32 * 0.05).sin() * 0.08; 2]);
    let mut project = fixture.project();
    project.timeline.tracks[0].clips[0].audio.effects = effects(1);
    for target in [f32::NAN, f32::INFINITY, -201.0, 1.0] {
        let mut invalid = project.clone();
        invalid.timeline.tracks[0].clips[0].audio.effects.leveling = Some(Leveling {
            target_lufs: target,
        });
        assert!(matches!(
            CheckedMixer::new(Arc::new(invalid)),
            Err(CheckedMixError::Unsupported(_))
        ));
    }
    for budget in [false, true] {
        let mut mixer = CheckedMixer::new(Arc::new(project.clone())).unwrap();
        if budget {
            mixer
                .health
                .decoded(MAX_DECODED_FRAMES as usize - 1)
                .unwrap();
        }
        let polls = Cell::new(0);
        let error = mixer
            .render_interruptible(0, &mut out, || {
                polls.set(polls.get() + 1);
                !budget && polls.get() > 8
            })
            .unwrap_err();
        assert_eq!(
            error,
            if budget {
                CheckedMixError::DecodeLimit
            } else {
                CheckedMixError::Interrupted
            }
        );
        assert_eq!(out, [0.0; 960]);
        assert_eq!(mixer.position(), 0);
        assert_eq!(
            mixer.render_interruptible(0, &mut out, || false),
            Err(error)
        );
    }
}

#[test]
fn exact_bounded_measurement_keys_never_inherit_global_or_prior_job_results() {
    let fixture = Fixture::new(96_000, |frame| [(frame as f32 * 0.04).sin() * 0.08; 2]);
    let mut project = fixture.project();
    project.timeline.tracks[0].clips[0].audio.effects = effects(0);
    let key = analysis::key(&project, &project.timeline.tracks[0].clips[0])
        .unwrap()
        .unwrap();
    assert_eq!(key.snap, Time::ZERO);
    let global = AudioAnalysis::shared();
    global.finish(
        &key,
        Loudness {
            integrated_lufs: Some(-1.0),
            peak: 1.0,
        },
    );
    let mut first = CheckedMixer::new(Arc::new(project.clone())).unwrap();
    let mut out = [0.0; 960];
    first.render_interruptible(0, &mut out, || false).unwrap();
    let measured = first.health.0.lock().unwrap().measurements[&key];
    assert!(measured.peak > 0.079 && measured.peak < 0.081);
    assert!(
        first.health.0.lock().unwrap().decoded > 96_000,
        "measurement and render share native accounting"
    );
    let mut second = CheckedMixer::new(Arc::new(project.clone())).unwrap();
    assert!(second.health.0.lock().unwrap().measurements.is_empty());
    second.render_interruptible(0, &mut out, || false).unwrap();
    assert_eq!(second.health.0.lock().unwrap().measurements[&key], measured);

    project.timeline.tracks[0].clips.clear();
    for index in 0..513 {
        let mut clip = Clip::new(
            Time::from_millis(index * 100),
            Time::from_millis(100),
            ClipSource::Media {
                media: project.media[0].id,
                video_stream: None,
                audio_stream: Some(key.stream),
            },
            Time(index),
            None,
        );
        clip.audio.effects = effects(0);
        project.timeline.insert_clip(0, clip).unwrap();
    }
    assert!(matches!(
        CheckedMixer::new(Arc::new(project)),
        Err(CheckedMixError::Unsupported(
            "checked measurement key limit"
        ))
    ));
}
