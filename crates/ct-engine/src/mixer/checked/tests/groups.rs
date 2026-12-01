//! Cold, raw group prepasses retain scoped identity and both strict budgets.
use super::*;
use ct_model::audio::{Ducking, Leveling, NoiseRemoval, Normalize};
use ct_model::{ClipId, Speed, Timeline};

fn wrap(
    mut project: Project,
    start: Time,
    source_in: Time,
    duration: Time,
    speed: Speed,
) -> (Project, ClipId) {
    let child = std::mem::replace(&mut project.timeline, Timeline::with_tracks(1));
    let length = child.end();
    let mut clip = Clip::new(
        start,
        duration,
        ClipSource::Group(Box::new(Group::new(child))),
        source_in,
        Some(length),
    );
    clip.speed = speed;
    let id = project.timeline.insert_clip(0, clip).unwrap();
    (project, id)
}

fn clip_mut(project: &mut Project, id: ClipId) -> &mut Clip {
    let at = project.timeline.find(id).unwrap();
    &mut project.timeline.tracks[at.track].clips[at.index]
}

fn ordinary(project: Arc<Project>, frames: usize) -> Vec<f32> {
    let mut mixer = OfflineMixer::new(project, RATE).with_analysis(AudioAnalysis::new());
    let mut out = vec![0.0; frames * 2];
    for (block, samples) in out.chunks_mut(960).enumerate() {
        mixer.render(Time::from_samples((block * 480) as i64, RATE), samples);
    }
    out
}

#[test]
fn cold_raw_group_normalize_level_noise_trim_and_speed_match_normal_group_measurement() {
    let fixture = Fixture::new(192_000, |frame| [(frame as f32 * 0.05).sin() * 0.8; 2]);
    for mode in 0..3 {
        let mut source = fixture.project();
        let other = source.timeline.tracks[0].clips[0].clone();
        source.timeline.add_track(1);
        source.timeline.insert_clip(1, other).unwrap();
        source.timeline.tracks[1].ducking = Some(Ducking::default());
        let (mut project, id) = wrap(
            source,
            Time::from_seconds(1.0),
            Time::from_seconds(1.0),
            Time::from_seconds(1.0),
            Speed::from_factor(2.0),
        );
        let wrapper = clip_mut(&mut project, id);
        wrapper.audio.effects.normalize = (mode != 1).then_some(Normalize { peak_db: -6.0 });
        wrapper.audio.effects.leveling = (mode != 0).then_some(Leveling { target_lufs: -18.0 });
        wrapper.audio.effects.noise_removal = (mode == 2).then_some(NoiseRemoval { amount: 0.5 });
        let wrapper = project.timeline.clip(id).unwrap();
        let ClipSource::Group(group) = &wrapper.source else {
            unreachable!()
        };
        let reference = crate::group_audio::measure(
            Arc::new(crate::nested::child_project(&project, group)),
            (wrapper.source_in, wrapper.source_out()),
            wrapper
                .audio
                .effects
                .noise_removal
                .map(|n| n.amount.to_bits()),
            crate::audio_analysis::Shaping::of(&wrapper.audio),
            AudioAnalysis::new(),
        );
        if mode == 0 {
            assert!(
                reference.peak > 1.1,
                "reference is a cold raw bus, not master limited"
            );
        }
        let project = Arc::new(project);
        let expected = ordinary(project.clone(), 96_000);
        let mut mixer = CheckedMixer::new(project).unwrap();
        let mut actual = vec![0.0; 96_000 * 2];
        for (index, block) in actual.chunks_mut(960).enumerate() {
            mixer
                .render_interruptible((index * 480) as u64, block, || false)
                .unwrap();
        }
        near(&actual, &expected, 0.0);
        assert_eq!(mixer.health.0.lock().unwrap().groups[&vec![id]], reference);
    }
}

#[test]
fn a_short_leveled_group_part_takes_the_loudness_of_the_mix_around_it_like_the_normal_one() {
    let fixture = Fixture::new(144_000, |frame| [(frame as f32 * 0.05).sin() * 0.08; 2]);
    let part = 14_400;
    let (mut project, id) = wrap(
        fixture.project(),
        Time::ZERO,
        Time::from_seconds(1.0),
        Time::from_samples(part as i64, RATE),
        Speed::NORMAL,
    );
    clip_mut(&mut project, id).audio.effects.leveling = Some(Leveling { target_lufs: -18.0 });
    let project = Arc::new(project);
    let expected = ordinary(project.clone(), part);
    let mut mixer = CheckedMixer::new(project).unwrap();
    let mut actual = vec![0.0; part * 2];
    for (index, block) in actual.chunks_mut(960).enumerate() {
        mixer
            .render_interruptible((index * 480) as u64, block, || false)
            .unwrap();
    }
    near(&actual, &expected, 0.0);
    let measured = mixer.health.0.lock().unwrap().groups[&vec![id]];
    assert!(measured.integrated_lufs.is_some(), "{measured:?}");
    let peak = |samples: &[f32]| samples.iter().fold(0.0f32, |p, s| p.max(s.abs()));
    let gain = peak(&actual) / peak(&fixture.source[48_000 * 2..(48_000 + part) * 2]);
    // About -22.6 LUFS leveled to -18: some 4.6 dB up.
    assert!(gain > 1.4, "leveled, not left at 0 dB: {gain}");
}

#[test]
fn nested_reused_local_ids_have_distinct_scope_results_and_new_jobs_start_empty() {
    let fixture = Fixture::new(96_000, |frame| [(frame as f32 * 0.04).sin() * 0.08; 2]);
    let mut root = fixture.project();
    root.timeline = Timeline::with_tracks(1);
    let mut scopes = Vec::new();
    for (offset, volume) in [(0, 0.25), (2, 1.0)] {
        let mut source = fixture.project();
        source.timeline.tracks[0].clips[0].audio.volume.value = volume;
        let (mut middle, inner) = wrap(
            source,
            Time::ZERO,
            Time::ZERO,
            Time::from_seconds(2.0),
            Speed::NORMAL,
        );
        clip_mut(&mut middle, inner).audio.effects.normalize = Some(Normalize { peak_db: -6.0 });
        let mut outer = Clip::new(
            Time::from_seconds(offset as f64),
            Time::from_seconds(2.0),
            ClipSource::Group(Box::new(Group::new(middle.timeline))),
            Time::ZERO,
            Some(Time::from_seconds(2.0)),
        );
        outer.audio.effects.leveling = Some(Leveling { target_lufs: -18.0 });
        let outer = root.timeline.insert_clip(0, outer).unwrap();
        scopes.push((outer, inner));
    }
    assert_eq!(
        scopes[0].1, scopes[1].1,
        "local IDs are deliberately reused"
    );
    let root = Arc::new(root);
    let expected = ordinary(root.clone(), 192_000);
    for _ in 0..2 {
        let mut mixer = CheckedMixer::new(root.clone()).unwrap();
        assert!(mixer.health.0.lock().unwrap().groups.is_empty());
        let mut out = vec![0.0; 192_000 * 2];
        for (index, block) in out.chunks_mut(960).enumerate() {
            mixer
                .render_interruptible((index * 480) as u64, block, || false)
                .unwrap();
        }
        near(&out, &expected, 0.0);
        let state = mixer.health.0.lock().unwrap();
        assert_eq!(state.groups.len(), 4);
        let quiet = state.groups[&vec![scopes[0].0, scopes[0].1]].peak;
        let loud = state.groups[&vec![scopes[1].0, scopes[1].1]].peak;
        assert!((quiet * 4.0 - loud).abs() < 0.000_001);
        assert!(
            state.group_frames > 192_000,
            "nested prepass work is counted too"
        );
    }
}

#[test]
fn silent_group_windows_and_zero_frame_prepasses_are_valid_without_fake_native_frames() {
    let fixture = Fixture::new(96_000, |_| [0.08; 2]);
    let mut source = fixture.project();
    source.timeline.tracks[0].clips[0].start = Time::from_seconds(2.0);
    let (mut project, id) = wrap(
        source,
        Time::ZERO,
        Time::ZERO,
        Time::from_seconds(1.0),
        Speed::NORMAL,
    );
    clip_mut(&mut project, id).audio.effects.normalize = Some(Normalize { peak_db: -6.0 });
    let mut mixer = CheckedMixer::new(Arc::new(project)).unwrap();
    let mut out = vec![7.0; 96_000];
    mixer.render_interruptible(0, &mut out, || false).unwrap();
    assert!(out.iter().all(|s| *s == 0.0));
    let state = mixer.health.0.lock().unwrap();
    assert_eq!(
        state.groups[&vec![id]],
        Loudness {
            integrated_lufs: None,
            peak: 0.0
        }
    );
    assert_eq!(state.decoded, 0);
    drop(state);
    let health = Health::default();
    let task = analysis::Task::Group(analysis::GroupTask {
        path: vec![ClipId(99)],
        project: Arc::new(Project::default()),
        range: (Time(1), Time(2)),
        noise: None,
        shaping: Default::default(),
    });
    analysis::measure(&task, &health, &RenderControl::never()).unwrap();
    let state = health.0.lock().unwrap();
    assert_eq!(state.group_frames, 0);
    assert_eq!(state.decoded, 0);
    assert_eq!(
        state.groups[&vec![ClipId(99)]],
        Loudness {
            integrated_lufs: None,
            peak: 0.0
        }
    );
}

#[test]
fn group_child_failures_cancel_and_both_shared_budgets_refuse_all_output() {
    let fixture = Fixture::new(96_000, |frame| {
        [if frame == 1000 { f32::NAN } else { 0.08 }; 2]
    });
    let (mut project, id) = wrap(
        fixture.project(),
        Time::ZERO,
        Time::from_millis(500),
        Time::from_seconds(1.0),
        Speed::NORMAL,
    );
    clip_mut(&mut project, id).audio.effects.normalize = Some(Normalize { peak_db: -6.0 });
    let mut mixer = CheckedMixer::new(Arc::new(project)).unwrap();
    let mut out = [7.0; 960];
    assert_eq!(
        mixer.render_interruptible(0, &mut out, || false),
        Err(CheckedMixError::NonFinite("decoded source"))
    );
    assert_eq!(out, [0.0; 960]);
    assert!(mixer.render_interruptible(0, &mut out, || false).is_err());
    let fixture = Fixture::new(96_000, |frame| [(frame as f32 * 0.04).sin() * 0.08; 2]);
    let (mut project, id) = wrap(
        fixture.project(),
        Time::ZERO,
        Time::ZERO,
        Time::from_seconds(2.0),
        Speed::NORMAL,
    );
    clip_mut(&mut project, id).audio.effects.leveling = Some(Leveling { target_lufs: -18.0 });
    for reason in 0..3 {
        let mut mixer = CheckedMixer::new(Arc::new(project.clone())).unwrap();
        if reason == 1 {
            mixer
                .health
                .decoded(MAX_DECODED_FRAMES as usize - 1)
                .unwrap();
        }
        if reason == 2 {
            mixer
                .health
                .group_mixed(MAX_GROUP_FRAMES as usize - 1)
                .unwrap();
        }
        let polls = Cell::new(0);
        let error = mixer
            .render_interruptible(0, &mut out, || {
                polls.set(polls.get() + 1);
                reason == 0 && polls.get() > 8
            })
            .unwrap_err();
        assert_eq!(
            error,
            match reason {
                0 => CheckedMixError::Interrupted,
                1 => CheckedMixError::DecodeLimit,
                _ => CheckedMixError::GroupMixLimit,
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
