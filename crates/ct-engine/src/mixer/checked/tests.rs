//! Owned generated WAVs and deterministic failure controls; no output devices.
use super::*;
use ct_model::{ClipSource, Group};
use std::cell::Cell;

use crate::mixer::track_bus::tests::fixture;
use fixture::{Fixture, near};

fn normal(project: Arc<Project>, frames: usize, pull: usize) -> Vec<f32> {
    let mut mixer = OfflineMixer::new(project, RATE);
    let mut out = vec![99.0; frames * 2];
    for start in (0..frames).step_by(pull) {
        let end = (start + pull).min(frames);
        mixer.render(
            Time::from_samples(start as i64, RATE),
            &mut out[start * 2..end * 2],
        );
    }
    out
}

fn checked(project: Arc<Project>, frames: usize, pull: usize) -> Vec<f32> {
    let mut mixer = CheckedMixer::new(project).unwrap();
    let mut out = vec![99.0; frames * 2];
    for start in (0..frames).step_by(pull) {
        let end = (start + pull).min(frames);
        mixer
            .render_interruptible(start as u64, &mut out[start * 2..end * 2], || false)
            .unwrap();
    }
    assert_eq!(mixer.position(), frames as u64);
    out
}

fn nested(mut project: Project) -> Project {
    for _ in 0..2 {
        let child = std::mem::take(&mut project.timeline);
        let length = child.end();
        project.timeline.add_track(0);
        project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    length,
                    ClipSource::Group(Box::new(Group::new(child))),
                    Time::ZERO,
                    Some(length),
                ),
            )
            .unwrap();
    }
    project
}

#[test]
fn checked_literal_pcm_and_nested_gain_effects_match_the_normal_post_master_pipeline() {
    let fixture = Fixture::new(12_000, |frame| {
        [if frame % 17 < 8 { 0.125 } else { -0.125 }, -0.0625]
    });
    let plain = fixture.project();
    let bus = fixture::render(plain.clone(), plain.timeline.tracks[0].id, 12_000, 241);
    near(&bus, &fixture.source, 0.0);
    let plain = Arc::new(plain);
    near(&checked(plain.clone(), 12_000, 241), &fixture.source, 0.0);
    near(
        &checked(plain.clone(), 12_000, 113),
        &normal(plain, 12_000, 113),
        0.0,
    );
    let mut project = fixture.project();
    let clip = &mut project.timeline.tracks[0].clips[0];
    clip.source_in = Time::from_samples(1000, RATE);
    clip.duration = Time::from_samples(8000, RATE);
    clip.audio.volume.value = 0.75;
    clip.audio.fade_in = Time::from_millis(20);
    clip.audio.fade_out = Time::from_millis(30);
    clip.audio.effects.compressor = Some(Default::default());
    clip.audio.effects.limiter = Some(Default::default());
    project.timeline.tracks[0].volume = 0.8;
    let project = Arc::new(nested(project));
    near(
        &checked(project.clone(), 8000, 157),
        &normal(project, 8000, 157),
        0.0,
    );
}

#[test]
fn missing_bindings_actual_open_bad_global_stream_and_empty_required_windows_refuse() {
    let fixture = Fixture::new(12_000, |_| [0.125, -0.125]);
    let mut missing = fixture.project();
    missing.media.clear();
    assert!(matches!(
        CheckedMixer::new(Arc::new(missing)),
        Err(CheckedMixError::MissingMedia(_))
    ));
    let mut bad_index = fixture.project();
    let ClipSource::Media { audio_stream, .. } = &mut bad_index.timeline.tracks[0].clips[0].source
    else {
        unreachable!()
    };
    *audio_stream = Some(17);
    assert!(matches!(
        CheckedMixer::new(Arc::new(bad_index.clone())),
        Err(CheckedMixError::MissingStream { stream: 17, .. })
    ));
    // The actual demuxed global index remains authoritative even if model metadata
    // has falsely advertised another one.
    bad_index.media[0].info.audio[0].index = 17;
    let mut missing_file = fixture.project();
    missing_file.media[0].path.set_extension("owned-missing");
    for project in [bad_index, missing_file] {
        let mut mixer = CheckedMixer::new(Arc::new(project)).unwrap();
        let mut out = vec![9.0; 960];
        assert!(matches!(
            mixer.render_interruptible(0, &mut out, || false),
            Err(CheckedMixError::Source(_))
        ));
        assert!(out.iter().all(|sample| *sample == 0.0));
        assert_eq!(mixer.position(), 0);
        out.fill(7.0);
        assert!(mixer.render_interruptible(0, &mut out, || false).is_err());
        assert!(out.iter().all(|sample| *sample == 0.0));
    }
    let mut empty_window = fixture.project();
    let clip = &mut empty_window.timeline.tracks[0].clips[0];
    clip.source_in = Time::from_samples(20_000, RATE);
    clip.source_len = None;
    let mut mixer = CheckedMixer::new(Arc::new(empty_window)).unwrap();
    let mut out = vec![9.0; 960];
    assert_eq!(
        mixer.render_interruptible(0, &mut out, || false),
        Err(CheckedMixError::EmptySourceWindow)
    );
    assert!(out.iter().all(|sample| *sample == 0.0));
}

#[test]
fn discarded_prefix_nonfinite_pcm_and_nested_failures_never_become_successful_silence() {
    let fixture = Fixture::new(12_000, |frame| {
        [if frame == 1000 { f32::NAN } else { 0.125 }, -0.125]
    });
    for grouped in [false, true] {
        let mut project = fixture.project();
        let clip = &mut project.timeline.tracks[0].clips[0];
        clip.source_in = Time::from_samples(5000, RATE);
        clip.duration = Time::from_samples(6000, RATE);
        let project = if grouped { nested(project) } else { project };
        let mut mixer = CheckedMixer::new(Arc::new(project)).unwrap();
        let mut out = vec![9.0; 960];
        assert_eq!(
            mixer.render_interruptible(0, &mut out, || false),
            Err(CheckedMixError::NonFinite("decoded source"))
        );
        assert!(out.iter().all(|sample| *sample == 0.0));
        assert_eq!(mixer.position(), 0);
        assert!(matches!(
            mixer.render_interruptible(0, &mut out, || false),
            Err(CheckedMixError::NonFinite(_))
        ));
    }
}

#[test]
fn invalid_requests_preserve_output_history_and_cancel_is_sticky_until_a_new_instance() {
    let fixture = Fixture::new(12_000, |_| [0.125, -0.125]);
    let project = Arc::new(fixture.project());
    let mut mixer = CheckedMixer::new(project.clone()).unwrap();
    let mut odd = [7.0; 3];
    assert_eq!(
        mixer.render_interruptible(0, &mut odd, || panic!("invalid request polled")),
        Err(CheckedMixError::InvalidBuffer)
    );
    assert_eq!(odd, [7.0; 3]);
    let mut out = vec![7.0; 960];
    assert_eq!(
        mixer.render_interruptible(1, &mut out, || panic!("noncontiguous request polled")),
        Err(CheckedMixError::NonContiguous)
    );
    assert!(out.iter().all(|sample| *sample == 7.0));
    mixer.next = u64::MAX;
    assert_eq!(
        mixer.render_interruptible(u64::MAX, &mut out, || panic!("overflow request polled")),
        Err(CheckedMixError::PositionOverflow)
    );
    assert!(out.iter().all(|sample| *sample == 7.0));
    mixer.next = 0;
    mixer.render_interruptible(0, &mut out, || false).unwrap();
    near(&out, &normal(project.clone(), 480, 480), 0.0);
    let polls = Cell::new(0);
    out.fill(7.0);
    assert_eq!(
        mixer.render_interruptible(480, &mut out, || {
            polls.set(polls.get() + 1);
            polls.get() > 3
        }),
        Err(CheckedMixError::Interrupted)
    );
    assert_eq!(mixer.position(), 480);
    assert!(out.iter().all(|sample| *sample == 0.0));
    out.fill(7.0);
    assert_eq!(
        mixer.render_interruptible(480, &mut out, || false),
        Err(CheckedMixError::Interrupted)
    );
    assert!(out.iter().all(|sample| *sample == 0.0));
    near(&checked(project, 12_000, 240), &fixture.source, 0.0);
}

#[test]
fn unchecked_analysis_clicks_and_numeric_overflow_domains_refuse_but_none_and_mute_are_silent() {
    let mut fixture = Fixture::new(12_000, |_| [0.125, -0.125]);
    for normalize in [false, true] {
        let mut project = fixture.project();
        let effects = &mut project.timeline.tracks[0].clips[0].audio.effects;
        if normalize {
            effects.normalize = Some(Default::default());
        } else {
            effects.leveling = Some(Default::default());
        }
        let measurement_effects = effects.clone();
        // Wrapper measurement is now checked too. Keep the original Unsupported
        // assertion against an actually out-of-domain wrapper target instead.
        let mut unsupported = project.clone();
        let leaf = unsupported.timeline.tracks[0].clips[0].id;
        let wrapper = unsupported.timeline.group_clips(&[leaf]).unwrap();
        let at = unsupported.timeline.find(wrapper).unwrap();
        unsupported.timeline.tracks[at.track].clips[at.index]
            .audio
            .effects = measurement_effects;
        let effects = &mut unsupported.timeline.tracks[at.track].clips[at.index]
            .audio
            .effects;
        if let Some(leveling) = &mut effects.leveling {
            leveling.target_lufs = 1.0;
        }
        if let Some(normalize) = &mut effects.normalize {
            normalize.peak_db = 1.0;
        }
        assert!(matches!(
            CheckedMixer::new(Arc::new(unsupported)),
            Err(CheckedMixError::Unsupported(_))
        ));
        project.timeline.tracks[0].muted = true;
        assert!(
            checked(Arc::new(project.clone()), 480, 480)
                .iter()
                .all(|sample| *sample == 0.0)
        );
        project.timeline.tracks[0].muted = false;
        let ClipSource::Media { audio_stream, .. } =
            &mut project.timeline.tracks[0].clips[0].source
        else {
            unreachable!()
        };
        *audio_stream = None;
        assert!(
            checked(Arc::new(project), 480, 480)
                .iter()
                .all(|sample| *sample == 0.0)
        );
    }
    let mut clicks = fixture.project();
    clicks.media[0].cursor = Some(fixture.clicks());
    let clip = &mut clicks.timeline.tracks[0].clips[0];
    let ClipSource::Media { video_stream, .. } = &mut clip.source else {
        unreachable!()
    };
    *video_stream = Some(0);
    // Source-qualified click feedback is supported; an invalid gain still refuses.
    clip.cursor.click_sound = Some(ct_model::cursor_effects::ClickSound { volume: 3.0 });
    assert!(matches!(
        CheckedMixer::new(Arc::new(clicks)),
        Err(CheckedMixError::Unsupported(_))
    ));
    let mut huge = fixture.project();
    huge.timeline.tracks[0].volume = f32::MAX;
    assert!(matches!(
        CheckedMixer::new(Arc::new(huge)),
        Err(CheckedMixError::Unsupported(_))
    ));
    let excessive = Fixture::new(12_000, |_| [17.0, 0.0]);
    let mut mixer = CheckedMixer::new(Arc::new(excessive.project())).unwrap();
    let mut out = vec![7.0; 960];
    assert_eq!(
        mixer.render_interruptible(0, &mut out, || false),
        Err(CheckedMixError::NumericRange("decoded source"))
    );
    assert!(out.iter().all(|sample| *sample == 0.0));
}

#[test]
fn checked_click_feedback_bypasses_nested_normalization_prepasses_and_matches_normal_output() {
    let mut fixture = Fixture::new(12_000, |frame| {
        [if frame % 17 < 8 { 0.0625 } else { -0.0625 }, -0.03125]
    });
    let mut project = fixture.project();
    project.media[0].cursor = Some(fixture.clicks());
    // Only the saved click binding uses this declared video stream. The actual
    // native decoder still opens the generated WAV's real global audio index0.
    project.media[0]
        .info
        .video
        .push(ct_model::media::VideoStreamInfo {
            index: 1,
            width: 32,
            height: 32,
            frame_rate: Some(ct_model::FrameRate::FPS_30),
            codec: "click-binding-only-fixture".into(),
            pixel_format: "rgba".into(),
            rotation: 0,
            bit_rate: None,
            title: Some(ct_model::media::stream_title::SCREEN.into()),
        });
    let clip = &mut project.timeline.tracks[0].clips[0];
    let ClipSource::Media { video_stream, .. } = &mut clip.source else {
        unreachable!()
    };
    *video_stream = Some(1);
    clip.cursor.click_sound = Some(ct_model::cursor_effects::ClickSound { volume: 0.5 });
    clip.audio.effects.normalize = Some(ct_model::audio::Normalize { peak_db: -12.0 });
    let leaf = clip.id;
    let wrapper = project.timeline.group_clips(&[leaf]).unwrap();
    let at = project.timeline.find(wrapper).unwrap();
    project.timeline.tracks[at.track].clips[at.index]
        .audio
        .effects
        .normalize = Some(ct_model::audio::Normalize { peak_db: -6.0 });
    let project = Arc::new(project);
    let actual = checked(project.clone(), 12_000, 137);
    let expected = normal(project.clone(), 12_000, 137);
    near(&actual, &expected, 0.0);
    let mut without = (*project).clone();
    let at = without.timeline.find(wrapper).unwrap();
    let ClipSource::Group(group) = &mut without.timeline.tracks[at.track].clips[at.index].source
    else {
        unreachable!()
    };
    group.timeline.tracks[0].clips[0].cursor.click_sound = None;
    let without = checked(Arc::new(without), 12_000, 137);
    assert!(
        actual
            .iter()
            .zip(without)
            .any(|(click, plain)| (*click - plain).abs() > 0.001)
    );
}

mod groups;
mod normalization;

#[test]
fn late_buffer_errors_and_shared_decode_budget_cannot_be_reported_as_valid_audio() {
    fn send<T: Send>() {}
    fn sync<T: Sync>() {}
    send::<CheckedMixer>();
    send::<Health>();
    sync::<Health>();
    let health = Health::default();
    health.decoded((MAX_DECODED_FRAMES - 1) as usize).unwrap();
    let nested = health.clone();
    nested.decoded(1).unwrap();
    assert_eq!(health.decoded(1), Err(CheckedMixError::DecodeLimit));
    let mut buffer = SourceBuffer::default();
    let mut calls = 0;
    let mut out = [9.0; 8];
    let error = CheckedMixError::Source("injected late decoder error".into());
    assert_eq!(
        buffer.read_checked(0, &mut out, RATE, &RenderControl::never(), || {
            calls += 1;
            if calls == 1 {
                Ok(Some(ct_media::AudioChunk {
                    pts: Time::ZERO,
                    samples: vec![0.125, -0.125],
                }))
            } else {
                Err(error.clone())
            }
        }),
        Err(error.clone())
    );
    assert_eq!(calls, 2);
    // This is the reader-buffer propagation seam, not a damaged-codec fixture.
    // SourceReader latches that error and the public CheckedMixer clears output.
    let mut mixer = CheckedMixer::new(Arc::new(Project::default())).unwrap();
    mixer.health.fail(error.clone());
    assert_eq!(
        mixer.render_interruptible(0, &mut out, || false),
        Err(error)
    );
    assert_eq!(out, [0.0; 8]);
    assert_eq!(mixer.position(), 0);
}
