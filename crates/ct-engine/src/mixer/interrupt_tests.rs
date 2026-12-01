//! The actual worker publication boundary, without a device or timing races.

use super::*;
use std::cell::Cell;

use crate::audio_interrupt_support::{Fixture, RATE};

#[test]
fn queued_seek_or_quit_interrupts_before_mixed_audio_reaches_the_sink() {
    for quit in [false, true] {
        let fixture = Fixture::new();
        let project = Arc::new(fixture.project(60_000));
        let mut mixer = OfflineMixer::for_playback(project.clone(), RATE);
        let (output, mut sink, mut device) = ct_audio::manual_output(RATE);
        output.set_paused(false);
        let (tx, rx) = crossbeam_channel::unbounded();
        let polls = Cell::new(0);
        let mut position = Time::ZERO;
        let mut buffer = vec![99.0; CHUNK_FRAMES * 2];
        let published = render_to_sink(&mut mixer, &mut position, &mut sink, &mut buffer, || {
            polls.set(polls.get() + 1);
            if polls.get() == 32 {
                tx.send(if quit {
                    MixerCmd::Quit
                } else {
                    MixerCmd::Seek(Time::from_samples(1_000, RATE))
                })
                .unwrap();
            }
            !rx.is_empty()
        });
        assert!(
            !published,
            "a request arriving during the source scan discards this render"
        );
        assert_eq!(polls.get(), 32, "the request stays latched");
        assert_eq!(device.ready_frames(), 0);
        assert_eq!(position, Time::ZERO);
        assert!(buffer.iter().all(|sample| *sample == 0.0));
        match rx.try_recv().unwrap() {
            MixerCmd::Quit => assert!(quit),
            MixerCmd::Seek(at) => {
                assert!(!quit);
                position = at;
            }
            MixerCmd::Project(..) | MixerCmd::ReloadSources { .. } => {
                panic!("unexpected project edit")
            }
        }

        // The interruption reset all decoder/effect history, so the next command's
        // output is exactly what a fresh worker would publish there.
        let mut expected = vec![0.0; buffer.len()];
        OfflineMixer::for_playback(project, RATE).render(position, &mut expected);
        assert!(render_to_sink(
            &mut mixer,
            &mut position,
            &mut sink,
            &mut buffer,
            || false
        ));
        assert_eq!(device.ready_frames(), CHUNK_FRAMES);
        let mut played = vec![0.0; buffer.len()];
        device.pull(&mut played);
        assert_eq!(played, expected);
    }
}

#[test]
fn complete_render_with_no_command_publishes_once() {
    let fixture = Fixture::new();
    let project = Arc::new(fixture.project(32));
    let mut mixer = OfflineMixer::for_playback(project.clone(), RATE);
    let (output, mut sink, mut device) = ct_audio::manual_output(RATE);
    output.set_paused(false);
    let mut position = Time::ZERO;
    let mut buffer = vec![0.0; CHUNK_FRAMES * 2];
    assert!(render_to_sink(
        &mut mixer,
        &mut position,
        &mut sink,
        &mut buffer,
        || false
    ));
    assert_eq!(position, Time::from_samples(CHUNK_FRAMES as i64, RATE));
    assert_eq!(device.ready_frames(), CHUNK_FRAMES);
    let mut expected = vec![0.0; buffer.len()];
    OfflineMixer::for_playback(project, RATE).render(Time::ZERO, &mut expected);
    let mut played = vec![0.0; buffer.len()];
    device.pull(&mut played);
    assert_eq!(played, expected);
}
