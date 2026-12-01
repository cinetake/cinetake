//! Command classification must preserve live effect and pitch state during edits.

use super::*;
use std::cell::Cell;

use crate::audio_interrupt_support::{Fixture, RATE};

fn warm_project(fixture: &Fixture) -> Arc<Project> {
    let mut project = fixture.project(0);
    let clip = &mut project.timeline.tracks[0].clips[0];
    clip.audio.pitch = 3.0;
    clip.audio.effects.compressor = Some(ct_model::audio::Compressor {
        threshold_db: -40.0,
        attack_ms: 100.0,
        makeup_db: 0.0,
        ..Default::default()
    });
    Arc::new(project)
}

fn warm_pair(project: Arc<Project>) -> (OfflineMixer, OfflineMixer, Time) {
    let mut actual = OfflineMixer::for_playback(project.clone(), RATE);
    let mut reference = OfflineMixer::for_playback(project, RATE);
    let mut a = vec![0.0; CHUNK_FRAMES * 2];
    let mut b = vec![0.0; CHUNK_FRAMES * 2];
    for block in 0..20 {
        let at = Time::from_samples(block * CHUNK_FRAMES as i64, RATE);
        actual.render(at, &mut a);
        reference.render(at, &mut b);
        assert_eq!(a, b);
    }
    assert!(a.iter().any(|sample| *sample != 0.0));
    (
        actual,
        reference,
        Time::from_samples(20 * CHUNK_FRAMES as i64, RATE),
    )
}

fn preserved_update(paused: bool, audible_settings: bool, visual_edit: bool) {
    let fixture = Fixture::new();
    let project = warm_project(&fixture);
    let (mut mixer, mut reference, mut position) = warm_pair(project.clone());
    let opened = SOURCES_OPENED.get();
    let mut updated = (*project).clone();
    let clip = &mut updated.timeline.tracks[0].clips[0];
    if audible_settings {
        clip.audio.pitch = 3.5;
        clip.audio.effects.compressor.as_mut().unwrap().threshold_db = -35.0;
    } else if visual_edit {
        clip.transform.opacity.value = 0.6;
    }
    let updated = Arc::new(updated);
    let expected_change = if audible_settings {
        AudioChange::Settings
    } else {
        AudioChange::None
    };
    assert_eq!(audio_change(&project, &updated), expected_change);
    let (output, mut sink, mut device) = ct_audio::manual_output(RATE);
    output.set_paused(paused);
    let (tx, rx) = crossbeam_channel::unbounded();
    let mut pending = VecDeque::new();
    let polls = Cell::new(0);
    let requests = RenderCommands::new(&rx, &mut pending, project, paused);
    let before = position;
    let mut actual = vec![0.0; CHUNK_FRAMES * 2];
    let published = render_to_sink(&mut mixer, &mut position, &mut sink, &mut actual, || {
        polls.set(polls.get() + 1);
        if polls.get() == 2 {
            tx.send(MixerCmd::Project(updated.clone(), before)).unwrap();
        }
        requests.poll()
    });
    drop(requests);
    assert!(
        published,
        "safe project updates must finish the current block"
    );
    assert!(polls.get() >= 2);
    let mut expected = vec![0.0; actual.len()];
    reference.render(before, &mut expected);
    assert_eq!(
        actual, expected,
        "the in-flight block keeps the old settings"
    );
    assert_eq!(device.ready_frames(), CHUNK_FRAMES);
    assert_eq!(
        position,
        before + Time::from_samples(CHUNK_FRAMES as i64, RATE)
    );
    assert_eq!(SOURCES_OPENED.get(), opened, "no decoder was reopened");
    output.set_paused(false);
    let mut played = vec![0.0; actual.len()];
    device.pull(&mut played);
    assert_eq!(played, expected);

    // Apply the retained command exactly where the worker's next iteration does.
    let Some(MixerCmd::Project(retained, at)) = pending.pop_front() else {
        panic!("the project command was lost");
    };
    assert_eq!(at, before);
    assert!(Arc::ptr_eq(&retained, &updated));
    assert!(pending.is_empty() && rx.is_empty());
    match expected_change {
        AudioChange::None => {
            mixer.project = retained.clone();
            reference.project = retained;
        }
        AudioChange::Settings => {
            mixer.update_project(retained.clone());
            reference.update_project(retained);
        }
        AudioChange::Layout => unreachable!(),
    }
    for block in 0..5 {
        let at = position + Time::from_samples(block * CHUNK_FRAMES as i64, RATE);
        mixer.render(at, &mut actual);
        reference.render(at, &mut expected);
        assert_eq!(
            actual, expected,
            "pitch/compressor state diverged after applying the edit"
        );
    }
    assert_eq!(
        SOURCES_OPENED.get(),
        opened,
        "continuous voices survive the edit"
    );
}

#[test]
fn identical_and_inaudible_projects_preserve_warmed_voices_even_while_paused() {
    for paused in [false, true] {
        for visual_edit in [false, true] {
            preserved_update(paused, false, visual_edit);
        }
    }
}

#[test]
fn settings_during_playback_preserve_warmed_pitch_and_compressor_state() {
    preserved_update(false, true, false);
}

#[test]
fn layout_and_paused_settings_interrupt_before_publication() {
    for (paused, layout) in [(false, true), (true, true), (true, false)] {
        let fixture = Fixture::new();
        let project = Arc::new(fixture.project(60_000));
        let mut updated = (*project).clone();
        if layout {
            updated.timeline.tracks[0].muted = true;
        } else {
            updated.timeline.tracks[0].volume = 0.5;
        }
        let updated = Arc::new(updated);
        let mut mixer = OfflineMixer::for_playback(project.clone(), RATE);
        let (output, mut sink, device) = ct_audio::manual_output(RATE);
        output.set_paused(paused);
        let (tx, rx) = crossbeam_channel::unbounded();
        let mut pending = VecDeque::new();
        let requests = RenderCommands::new(&rx, &mut pending, project, paused);
        let polls = Cell::new(0);
        let mut position = Time::ZERO;
        let mut buffer = vec![7.0; CHUNK_FRAMES * 2];
        assert!(!render_to_sink(
            &mut mixer,
            &mut position,
            &mut sink,
            &mut buffer,
            || {
                polls.set(polls.get() + 1);
                if polls.get() == 32 {
                    tx.send(MixerCmd::Project(updated.clone(), Time::ZERO))
                        .unwrap();
                }
                requests.poll()
            }
        ));
        drop(requests);
        assert_eq!(position, Time::ZERO);
        assert_eq!(device.ready_frames(), 0);
        assert!(buffer.iter().all(|sample| *sample == 0.0));
        assert!(mixer.voices.is_empty());
        assert!(matches!(pending.pop_front(), Some(MixerCmd::Project(..))));
        assert!(pending.is_empty() && rx.is_empty());
    }
}

#[test]
fn retained_safe_edits_seek_and_quit_keep_fifo_order_across_poll_batches() {
    let project = Arc::new(Project::default());
    let (tx, rx) = crossbeam_channel::unbounded();
    for index in 0..40 {
        tx.send(MixerCmd::Project(project.clone(), Time::from_millis(index)))
            .unwrap();
    }
    tx.send(MixerCmd::Seek(Time::from_millis(40))).unwrap();
    tx.send(MixerCmd::Project(project.clone(), Time::from_millis(41)))
        .unwrap();
    tx.send(MixerCmd::Quit).unwrap();
    let mut pending = VecDeque::new();
    let requests = RenderCommands::new(&rx, &mut pending, project, false);
    assert!(
        !requests.poll(),
        "bounded first batch contains only safe edits"
    );
    assert!(requests.poll(), "the next batch reaches Seek");
    assert!(
        requests.poll(),
        "cancellation stays latched without consuming later commands"
    );
    drop(requests);
    for index in 0..40 {
        assert!(
            matches!(pending.pop_front(), Some(MixerCmd::Project(_, at)) if at == Time::from_millis(index))
        );
    }
    assert!(matches!(pending.pop_front(), Some(MixerCmd::Seek(at)) if at == Time::from_millis(40)));
    assert!(pending.is_empty());
    assert!(matches!(rx.try_recv(), Ok(MixerCmd::Project(_, at)) if at == Time::from_millis(41)));
    assert!(matches!(rx.try_recv(), Ok(MixerCmd::Quit)));
    assert!(rx.is_empty());
}

#[test]
fn seek_and_quit_interrupt_but_disconnection_does_not_create_a_false_request() {
    for quit in [false, true] {
        let fixture = Fixture::new();
        let project = Arc::new(fixture.project(60_000));
        let mut mixer = OfflineMixer::for_playback(project.clone(), RATE);
        let (_output, mut sink, device) = ct_audio::manual_output(RATE);
        let (tx, rx) = crossbeam_channel::unbounded();
        let mut pending = VecDeque::new();
        let requests = RenderCommands::new(&rx, &mut pending, project, true);
        let polls = Cell::new(0);
        let mut position = Time::ZERO;
        let mut buffer = vec![7.0; CHUNK_FRAMES * 2];
        assert!(!render_to_sink(
            &mut mixer,
            &mut position,
            &mut sink,
            &mut buffer,
            || {
                polls.set(polls.get() + 1);
                if polls.get() == 32 {
                    tx.send(if quit {
                        MixerCmd::Quit
                    } else {
                        MixerCmd::Seek(Time::ZERO)
                    })
                    .unwrap();
                }
                requests.poll()
            }
        ));
        drop(requests);
        assert_eq!(polls.get(), 32);
        assert_eq!(position, Time::ZERO);
        assert_eq!(device.ready_frames(), 0);
        assert!(buffer.iter().all(|sample| *sample == 0.0));
        assert!(mixer.voices.is_empty());
        assert_eq!(pending.len(), 1);
        assert!(rx.is_empty());
    }
    let (tx, rx) = crossbeam_channel::unbounded();
    drop(tx);
    let mut pending = VecDeque::new();
    let requests = RenderCommands::new(&rx, &mut pending, Arc::new(Project::default()), false);
    assert!(!requests.poll());
    assert!(!requests.poll());
}
