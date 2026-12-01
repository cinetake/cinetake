//! Exercise the single-file worker's decode/trim/publication boundary.

use super::*;
use std::cell::Cell;

use crate::audio_interrupt_support::{Fixture, RATE};

#[test]
fn queued_seek_or_quit_interrupts_source_scan_before_publication() {
    for quit in [false, true] {
        let fixture = Fixture::new();
        let project = fixture.project(0);
        let path = &project.media[0].path;
        let mut decoder = AudioDecoder::open(path, None, RATE, 2).unwrap();
        let old_target = Time::from_samples(60_000, RATE);
        decoder.seek(old_target).unwrap();
        let mut pending = None;
        let mut trim_to = Some(old_target);
        let (output, mut sink, mut device) = ct_audio::manual_output(RATE);
        output.set_paused(false);
        let (tx, rx) = crossbeam_channel::unbounded();
        let polls = Cell::new(0);
        let next_target = Time::from_samples(1_600, RATE);
        let result = audio_step(&mut decoder, &mut pending, &mut trim_to, &mut sink, || {
            polls.set(polls.get() + 1);
            if polls.get() == 32 {
                tx.send(if quit {
                    AudioCmd::Quit
                } else {
                    AudioCmd::Seek(next_target)
                })
                .unwrap();
            }
            !rx.is_empty()
        });
        assert!(matches!(result, Err(ct_media::MediaError::Cancelled)));
        assert_eq!(device.ready_frames(), 0);
        assert_eq!(trim_to, Some(old_target));
        match rx.try_recv().unwrap() {
            AudioCmd::Quit => assert!(quit),
            AudioCmd::Seek(at) => assert_eq!(at, next_target),
        }

        // Replacing an interrupted seek must remain a usable decoder, not EOF.
        decoder.seek(next_target).unwrap();
        pending = None;
        trim_to = Some(next_target);
        assert!(
            audio_step(&mut decoder, &mut pending, &mut trim_to, &mut sink, || {
                false
            })
            .unwrap()
        );
        assert!(pending.is_none());
        assert!(trim_to.is_none());
        let mut reference = AudioDecoder::open(path, None, RATE, 2).unwrap();
        reference.seek(next_target).unwrap();
        let mut chunk = reference.next_chunk().unwrap().unwrap();
        assert!(chunk.trim_before(next_target, RATE, 2));
        assert_eq!(device.ready_frames(), chunk.samples.len() / 2);
        let mut played = vec![0.0; chunk.samples.len()];
        device.pull(&mut played);
        assert_eq!(played, chunk.samples);
    }
}

#[test]
fn pending_chunk_is_preserved_when_command_is_already_waiting() {
    let fixture = Fixture::new();
    let project = fixture.project(0);
    let mut decoder = AudioDecoder::open(&project.media[0].path, None, RATE, 2).unwrap();
    let original = decoder.next_chunk().unwrap().unwrap();
    let expected = original.samples.clone();
    let pts = original.pts;
    let mut pending = Some(original);
    let mut trim_to = None;
    let (_output, mut sink, device) = ct_audio::manual_output(RATE);
    assert!(matches!(
        audio_step(&mut decoder, &mut pending, &mut trim_to, &mut sink, || true),
        Err(ct_media::MediaError::Cancelled)
    ));
    let retained = pending.unwrap();
    assert_eq!(retained.samples, expected);
    assert_eq!(retained.pts, pts);
    assert_eq!(device.ready_frames(), 0);
}
