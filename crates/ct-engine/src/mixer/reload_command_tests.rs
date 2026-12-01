//! Explicit source reload is disruptive even when serialized project data is equal.

use super::*;
use crate::audio_interrupt_support::{Fixture, RATE};
use ct_audio::dsp::Loudness;
use std::cell::Cell;

fn marked_analysis(project: &Project, peak: f32) -> (AudioAnalysis, AnalysisKey) {
    let key = AnalysisKey::of(project, &project.timeline.tracks[0].clips[0]).unwrap();
    let analysis = AudioAnalysis::new();
    analysis.finish(
        &key,
        Loudness {
            integrated_lufs: None,
            peak,
        },
    );
    (analysis, key)
}

#[test]
fn equal_project_source_reload_interrupts_before_partial_sink_publication() {
    for paused in [false, true] {
        let fixture = Fixture::new();
        let project = Arc::new(fixture.project(60_000));
        let (analysis, key) = marked_analysis(&project, 0.25);
        let mut mixer = OfflineMixer::for_playback(project.clone(), RATE);
        let (output, mut sink, mut device) = ct_audio::manual_output(RATE);
        output.set_paused(paused);
        let old_samples = [0.25, -0.25, 0.5, -0.5];
        assert_eq!(sink.push(&old_samples), 2);
        assert_eq!(device.cleared_at(), 0);
        let (tx, rx) = crossbeam_channel::unbounded();
        let mut pending = VecDeque::new();
        let requests = RenderCommands::new(&rx, &mut pending, project.clone(), paused);
        let polls = Cell::new(0);
        let mut position = Time::ZERO;
        let mut buffer = vec![7.0; CHUNK_FRAMES * 2];
        let published = render_to_sink(&mut mixer, &mut position, &mut sink, &mut buffer, || {
            polls.set(polls.get() + 1);
            if polls.get() == 32 {
                tx.send(MixerCmd::ReloadSources {
                    project: project.clone(),
                    at: Time::from_millis(40),
                    analysis: analysis.clone(),
                })
                .unwrap();
            }
            requests.poll()
        });
        drop(requests);
        assert!(
            !published,
            "an equal-model reload must cancel the in-flight old source block"
        );
        assert_eq!(polls.get(), 32);
        assert_eq!(
            position,
            Time::ZERO,
            "discarded work cannot advance the producer clock"
        );
        assert!(buffer.iter().all(|sample| *sample == 0.0));
        assert!(mixer.voices.is_empty());
        assert_eq!(
            device.cleared_at(),
            2,
            "the disruptive poll discards old queued frames before worker dispatch"
        );
        assert_eq!(
            device.ready_frames(),
            0,
            "neither old nor partial samples remain audible"
        );
        output.set_paused(false);
        let mut previous = [7.0; 4];
        device.pull(&mut previous);
        assert_eq!(
            previous, [0.0; 4],
            "the consumer honors the published discard boundary"
        );
        let Some(MixerCmd::ReloadSources {
            project: retained,
            at,
            analysis: retained_analysis,
        }) = pending.pop_front()
        else {
            panic!("reload was lost during interruption")
        };
        assert!(Arc::ptr_eq(&project, &retained));
        assert_eq!(at, Time::from_millis(40));
        assert_eq!(retained_analysis.get(&key).unwrap().peak, 0.25);
        assert!(pending.is_empty() && rx.is_empty());
    }
}

#[test]
fn reload_keeps_exact_analysis_payload_and_fifo_without_consuming_later_commands() {
    let fixture = Fixture::new();
    let project = Arc::new(fixture.project(0));
    let (first_analysis, key) = marked_analysis(&project, 0.25);
    let (later_analysis, _) = marked_analysis(&project, 0.5);
    let (tx, rx) = crossbeam_channel::unbounded();
    for index in 0..40 {
        tx.send(MixerCmd::Project(project.clone(), Time::from_millis(index)))
            .unwrap();
    }
    tx.send(MixerCmd::ReloadSources {
        project: project.clone(),
        at: Time::from_millis(40),
        analysis: first_analysis,
    })
    .unwrap();
    tx.send(MixerCmd::Project(project.clone(), Time::from_millis(41)))
        .unwrap();
    tx.send(MixerCmd::Seek(Time::from_millis(42))).unwrap();
    tx.send(MixerCmd::ReloadSources {
        project: project.clone(),
        at: Time::from_millis(43),
        analysis: later_analysis,
    })
    .unwrap();
    tx.send(MixerCmd::Quit).unwrap();
    let mut pending = VecDeque::new();
    let requests = RenderCommands::new(&rx, &mut pending, project.clone(), false);
    assert!(
        !requests.poll(),
        "first bounded batch contains only safe edits"
    );
    assert!(
        requests.poll(),
        "the second batch reaches explicit source reload"
    );
    assert!(
        requests.poll(),
        "cancellation stays latched before the next command"
    );
    drop(requests);
    for index in 0..40 {
        assert!(matches!(pending.pop_front(), Some(MixerCmd::Project(_, at))
            if at == Time::from_millis(index)));
    }
    let Some(MixerCmd::ReloadSources {
        project: retained,
        at,
        analysis,
    }) = pending.pop_front()
    else {
        panic!("first reload was lost")
    };
    assert!(Arc::ptr_eq(&project, &retained));
    assert_eq!(at, Time::from_millis(40));
    assert_eq!(analysis.get(&key).unwrap().peak, 0.25);
    assert!(pending.is_empty());
    assert!(matches!(rx.try_recv(), Ok(MixerCmd::Project(_, at)) if at == Time::from_millis(41)));
    assert!(matches!(rx.try_recv(), Ok(MixerCmd::Seek(at)) if at == Time::from_millis(42)));
    let Ok(MixerCmd::ReloadSources {
        project: retained,
        at,
        analysis,
    }) = rx.try_recv()
    else {
        panic!("later reload was consumed or reordered")
    };
    assert!(Arc::ptr_eq(&project, &retained));
    assert_eq!(at, Time::from_millis(43));
    assert_eq!(analysis.get(&key).unwrap().peak, 0.5);
    assert!(matches!(rx.try_recv(), Ok(MixerCmd::Quit)));
    assert!(rx.is_empty());
}
