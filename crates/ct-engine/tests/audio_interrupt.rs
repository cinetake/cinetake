//! Cooperative cancellation clears partial audio and leaves a reusable mixer.

use std::cell::Cell;
use std::sync::Arc;

use ct_engine::mixer::OfflineMixer;
use ct_model::{Clip, ClipSource, Group, Project, Speed, Time};

#[path = "audio_interrupt/support.rs"]
mod support;
use support::{FRAMES, Fixture, RATE};

const PULL: usize = 480;
const BUDGET: usize = 32;

fn exhausted(polls: &Cell<usize>) -> bool {
    polls.set(polls.get() + 1);
    polls.get() >= BUDGET
}

fn assert_same(actual: &[f32], expected: &[f32]) {
    assert_eq!(actual.len(), expected.len());
    let mismatch = actual
        .iter()
        .zip(expected)
        .enumerate()
        .find_map(|(index, (&a, &e))| (a != e).then_some((index, a, e)));
    assert!(mismatch.is_none(), "first scalar mismatch: {mismatch:?}");
}

fn assert_reusable(mixer: &mut OfflineMixer, project: Arc<Project>, start: i64) {
    let mut fresh = OfflineMixer::new(project, RATE);
    for block in 0..3 {
        let position = Time::from_samples(start + block * PULL as i64, RATE);
        let mut actual = vec![0.0; PULL * 2];
        let mut expected = vec![0.0; PULL * 2];
        mixer.render(position, &mut actual);
        fresh.render(position, &mut expected);
        assert!(expected.iter().any(|sample| *sample != 0.0));
        assert_same(&actual, &expected);
    }
}

fn wrap(child: Project) -> Project {
    let mut parent = child.clone();
    parent.timeline = Project::default().timeline;
    let end = child.timeline.end();
    parent
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                end,
                ClipSource::Group(Box::new(Group {
                    timeline: child.timeline,
                    canvas: None,
                })),
                Time::ZERO,
                Some(end),
            ),
        )
        .unwrap();
    parent
}

#[test]
fn immediate_interruption_reports_error_and_clears_the_entire_output() {
    let fixture = Fixture::new();
    let project = Arc::new(fixture.project(0));
    let mut mixer = OfflineMixer::new(project.clone(), RATE);
    let mut output = vec![7.0; PULL * 2];
    let result = mixer.render_interruptible(Time::ZERO, &mut output, || true);
    assert!(result.is_err());
    assert!(output.iter().all(|sample| *sample == 0.0));
    assert_reusable(&mut mixer, project, 800);
}

#[test]
fn counted_seek_interrupts_mid_decode_and_reuse_matches_a_fresh_mixer() {
    let fixture = Fixture::new();
    let project = Arc::new(fixture.project(60_000));
    let mut mixer = OfflineMixer::new(project.clone(), RATE);
    let polls = Cell::new(0);
    let mut output = vec![7.0; PULL * 2];
    let result = mixer.render_interruptible(Time::ZERO, &mut output, || exhausted(&polls));
    assert!(result.is_err(), "counted seek finished before interruption");
    assert!(polls.get() >= BUDGET);
    assert!(output.iter().all(|sample| *sample == 0.0));
    assert_reusable(&mut mixer, project, 800);
}

#[test]
fn a_false_predicate_matches_synchronous_render_across_chunk_boundaries() {
    let fixture = Fixture::new();
    let project = Arc::new(fixture.project(60_000));
    let mut controlled = OfflineMixer::new(project.clone(), RATE);
    let mut synchronous = OfflineMixer::new(project, RATE);
    for block in 0..3 {
        let position = Time::from_samples(block * PULL as i64, RATE);
        let mut actual = vec![7.0; PULL * 2];
        let mut expected = vec![0.0; PULL * 2];
        assert!(
            controlled
                .render_interruptible(position, &mut actual, || false)
                .is_ok()
        );
        synchronous.render(position, &mut expected);
        assert!(expected.iter().any(|sample| *sample != 0.0));
        assert_same(&actual, &expected);
    }
}

#[test]
fn nested_groups_with_speed_and_pitch_share_interruption_and_reset() {
    let fixture = Fixture::new();
    let mut project = wrap(wrap(fixture.project(60_000)));
    let clip = &mut project.timeline.tracks[0].clips[0];
    clip.speed = Speed::from_factor(2.0);
    clip.audio.pitch = 3.0;
    clip.duration = Time::from_samples(((FRAMES - 60_000) / 2) as i64, RATE);
    let project = Arc::new(project);
    let mut mixer = OfflineMixer::new(project.clone(), RATE);
    let polls = Cell::new(0);
    let mut output = vec![7.0; PULL * 2];
    let result = mixer.render_interruptible(Time::ZERO, &mut output, || exhausted(&polls));
    assert!(result.is_err(), "nested decode ignored interruption");
    assert!(polls.get() >= BUDGET);
    assert!(output.iter().all(|sample| *sample == 0.0));
    assert_reusable(&mut mixer, project, 800);
}

#[test]
fn interruption_during_a_short_forward_skip_does_not_stall_history_or_poison_reuse() {
    let fixture = Fixture::new();
    let project = Arc::new(fixture.project(0));
    let mut mixer = OfflineMixer::new(project.clone(), RATE);
    let mut warm = vec![0.0; PULL * 2];
    mixer.render(Time::ZERO, &mut warm);
    assert!(warm.iter().any(|sample| *sample != 0.0));

    // Less than the one-second reuse threshold: History must advance the
    // existing voice, so an interrupted fill must terminate its progress loop.
    let polls = Cell::new(0);
    let mut output = vec![7.0; PULL * 2];
    let result = mixer.render_interruptible(Time::from_samples(30_000, RATE), &mut output, || {
        exhausted(&polls)
    });
    assert!(result.is_err(), "history skip finished before interruption");
    assert!(polls.get() >= BUDGET);
    assert!(output.iter().all(|sample| *sample == 0.0));
    assert_reusable(&mut mixer, project, 1_600);
}

#[test]
fn a_one_shot_request_at_the_completed_mix_discards_audio_and_latches() {
    let fixture = Fixture::new();
    let project = Arc::new(fixture.project(32));
    let polls = Cell::new(0);
    let mut complete = vec![0.0; PULL * 2];
    OfflineMixer::new(project.clone(), RATE)
        .render_interruptible(Time::ZERO, &mut complete, || {
            polls.set(polls.get() + 1);
            false
        })
        .unwrap();
    assert!(complete.iter().any(|sample| *sample != 0.0));
    let final_poll = polls.get();
    assert!(final_poll > 1);

    // Calibrate against the same deterministic decode, then request cancellation
    // only once, at the public completion boundary after audio has been mixed.
    polls.set(0);
    let mut mixer = OfflineMixer::new(project.clone(), RATE);
    let mut output = vec![7.0; PULL * 2];
    let result = mixer.render_interruptible(Time::ZERO, &mut output, || {
        polls.set(polls.get() + 1);
        polls.get() == final_poll
    });
    assert!(result.is_err());
    assert_eq!(polls.get(), final_poll);
    assert!(output.iter().all(|sample| *sample == 0.0));
    assert_reusable(&mut mixer, project, 800);
}

#[test]
fn cancelling_audio_export_removes_its_partial_output() {
    use ct_engine::export::{ExportError, ExportJob, ExportKind, export};
    use std::sync::atomic::{AtomicBool, Ordering};

    let fixture = Fixture::new();
    let project = fixture.project(32);
    let path = fixture.path().with_file_name("cancelled.wav");
    let job = ExportJob {
        path: path.clone(),
        range: (Time::ZERO, project.timeline.end()),
        size: [320, 180],
        frame_rate: ct_model::FrameRate::FPS_30,
        kind: ExportKind::Audio(ct_media::AudioSettings {
            encoder: "pcm_f32le".into(),
            sample_rate: RATE,
            channels: 2,
            bitrate: None,
        }),
        chapters: false,
        mux: ct_media::MuxOptions {
            container: ct_media::Container::Wav,
            fast_start: false,
        },
        fit: Default::default(),
        captions: Default::default(),
        mark_synthetic: true,
    };
    let cancel = AtomicBool::new(false);
    let progress_count = Cell::new(0);
    let result = export(&project, &job, None, &cancel, |_| {
        progress_count.set(progress_count.get() + 1);
        cancel.store(true, Ordering::Relaxed);
    });
    assert!(matches!(result, Err(ExportError::Cancelled)));
    assert_eq!(progress_count.get(), 1);
    assert!(!path.exists(), "the normal export cleanup must still run");
}
