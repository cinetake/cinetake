use super::*;
use ct_model::cursor::{CursorSample, CursorTrack};
use std::cell::Cell;
use std::time::Duration;

mod controls;
mod shared_log;

fn shape(red: u8) -> CursorImage {
    CursorImage {
        width: 2,
        height: 2,
        hotspot: [1, 0],
        rgba: vec![
            red, 20, 30, 255, 40, red, 60, 128, 70, 80, red, 255, red, 100, 110, 0,
        ],
    }
}

fn at(milliseconds: u64) -> Time {
    Time::from_millis(milliseconds as i64)
}

fn parsed(bytes: &[u8]) -> CursorTrack {
    CursorTrack::parse(std::io::Cursor::new(bytes))
}

#[test]
fn a_failed_shape_is_retried_and_stationary_recovery_writes_a_new_sample() {
    let mut state = CursorSamples::default();
    let mut bytes = Vec::new();
    let now = Instant::now();
    let calls = Cell::new(0);
    {
        let mut writer = CursorWriter::new(&mut bytes, 320, 200).unwrap();
        state
            .record(
                &mut writer,
                ([17, 23], 7, true),
                now,
                || at(0),
                |_| {
                    calls.set(calls.get() + 1);
                    None
                },
            )
            .unwrap();
        state
            .record(
                &mut writer,
                ([17, 23], 7, true),
                now + Duration::from_millis(100),
                || at(100),
                |_| {
                    calls.set(calls.get() + 1);
                    Some(shape(190))
                },
            )
            .unwrap();
    }
    assert_eq!(
        calls.get(),
        2,
        "a failed first native lookup must not permanently resolve the handle"
    );
    let track = parsed(&bytes);
    assert_eq!(track.images.len(), 1);
    assert_eq!(track.images.get(&1), Some(&shape(190)));
    assert!(!track.images.contains_key(&0));
    assert_eq!(
        track.samples,
        vec![
            CursorSample {
                t: at(0),
                x: 17.0,
                y: 23.0,
                image: 0,
                visible: true
            },
            CursorSample {
                t: at(100),
                x: 17.0,
                y: 23.0,
                image: 1,
                visible: true
            },
        ]
    );
}

#[test]
fn an_unresolved_sample_never_aliases_a_different_shape_that_succeeds_first() {
    let mut state = CursorSamples::default();
    let mut bytes = Vec::new();
    let now = Instant::now();
    {
        let mut writer = CursorWriter::new(&mut bytes, 320, 200).unwrap();
        for (milliseconds, handle, image) in [
            (0, 11, None),
            (100, 22, Some(shape(80))),
            (200, 11, Some(shape(160))),
        ] {
            state
                .record(
                    &mut writer,
                    ([9, 12], handle, true),
                    now + Duration::from_millis(milliseconds),
                    || at(milliseconds),
                    |_| image,
                )
                .unwrap();
        }
    }
    let track = parsed(&bytes);
    assert_eq!(
        track
            .samples
            .iter()
            .map(|sample| sample.image)
            .collect::<Vec<_>>(),
        [0, 1, 2]
    );
    assert!(
        !track.images.contains_key(&track.samples[0].image),
        "an unresolved observation must remain unresolved"
    );
    assert_eq!(track.images.get(&track.samples[1].image), Some(&shape(80)));
    assert_eq!(track.images.get(&track.samples[2].image), Some(&shape(160)));
    assert_eq!(state.images.len(), 2);
}

#[test]
fn repeated_failures_have_a_global_retry_bound_and_no_id_or_stationary_record_growth() {
    let mut state = CursorSamples::default();
    let mut bytes = Vec::new();
    let now = Instant::now();
    let calls = Cell::new(0);
    {
        let mut writer = CursorWriter::new(&mut bytes, 320, 200).unwrap();
        for milliseconds in 0..1_000 {
            state
                .record(
                    &mut writer,
                    ([8, 9], milliseconds as usize + 1, true),
                    now + Duration::from_millis(milliseconds),
                    || at(milliseconds),
                    |_| {
                        calls.set(calls.get() + 1);
                        None
                    },
                )
                .unwrap();
        }
    }
    assert_eq!(
        calls.get(),
        10,
        "changing failed handles must not bypass the 100ms cooldown"
    );
    assert!(
        state.images.is_empty(),
        "failed handles allocate no cached ID"
    );
    let track = parsed(&bytes);
    assert!(track.images.is_empty());
    assert_eq!(
        track.samples.len(),
        1,
        "a missing bitmap alone creates no new movement"
    );
    assert_eq!(track.samples[0].image, 0);
    assert_eq!(
        bytes.iter().filter(|byte| **byte == b'\n').count(),
        2,
        "only header and first movement"
    );
}

#[test]
fn known_shapes_bypass_cooldown_and_unknown_shapes_retry_at_the_boundary() {
    let mut state = CursorSamples::default();
    let mut bytes = Vec::new();
    let now = Instant::now();
    {
        let mut writer = CursorWriter::new(&mut bytes, 320, 200).unwrap();
        state
            .record(
                &mut writer,
                ([1, 2], 11, true),
                now,
                || at(0),
                |_| Some(shape(40)),
            )
            .unwrap();
        state
            .record(
                &mut writer,
                ([1, 2], 22, true),
                now + Duration::from_millis(1),
                || at(1),
                |_| None,
            )
            .unwrap();
        state
            .record(
                &mut writer,
                ([1, 2], 11, true),
                now + Duration::from_millis(2),
                || at(2),
                |_| panic!("known shape needs no native retry"),
            )
            .unwrap();
        state
            .record(
                &mut writer,
                ([1, 2], 33, true),
                now + Duration::from_millis(100),
                || at(100),
                |_| panic!("unknown shape is still cooling down"),
            )
            .unwrap();
        state
            .record(
                &mut writer,
                ([1, 2], 22, true),
                now + Duration::from_millis(101),
                || at(101),
                |_| Some(shape(140)),
            )
            .unwrap();
    }
    let track = parsed(&bytes);
    assert_eq!(
        track
            .samples
            .iter()
            .map(|sample| sample.image)
            .collect::<Vec<_>>(),
        [1, 0, 1, 0, 2]
    );
    assert_eq!(track.images.get(&1), Some(&shape(40)));
    assert_eq!(track.images.get(&2), Some(&shape(140)));
}
