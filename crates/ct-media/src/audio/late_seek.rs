//! A rate first discovered after packet seeking must retain its conversion phase.

use super::*;

use crate::test_ffmpeg as ffmpeg_tools;
mod fixture;
mod fractional;
mod state;
use fixture::Fixture;

const RATE: u32 = 48_000;
const SEEK: i64 = 81_920;
const TARGET: i64 = SEEK + 8192;
const WINDOW: usize = 2048;

fn read_window(decoder: &mut AudioDecoder, target: i64) -> Vec<f32> {
    let mut result = Vec::new();
    let target = Time::from_samples(target, RATE);
    while result.len() < WINDOW * 2 {
        let mut chunk = decoder
            .next_chunk()
            .unwrap()
            .expect("fixture window exists");
        if !chunk.trim_before(target, RATE, 2) {
            continue;
        }
        assert_eq!(
            chunk.pts,
            target + Time::from_samples(result.len() as i64 / 2, RATE),
            "seek output stays on the original output sample grid"
        );
        result.extend(chunk.samples);
    }
    result.truncate(WINDOW * 2);
    result
}

fn assert_reference(decoder: &mut AudioDecoder, fixture: &Fixture) {
    let actual = read_window(decoder, TARGET);
    let expected = &fixture.reference[TARGET as usize * 2..][..WINDOW * 2];
    let differences = actual.iter().zip(expected).filter(|(a, b)| a != b).count();
    assert_eq!(
        differences, 0,
        "late samples match independent sequential CLI PCM"
    );
}

#[test]
fn late_seek_sequential_and_seek_before_rate_boundary_preserve_reference() {
    let fixture = Fixture::new(44_100);
    assert_reference(&mut fixture.open(), &fixture);
    let mut decoder = fixture.open();
    decoder.seek(Time::from_samples(24_000, RATE)).unwrap();
    assert!(!decoder.counted_from_origin);
    assert_reference(&mut decoder, &fixture);
}

#[test]
fn late_seek_fresh_packet_seek_into_new_rate_preserves_reference() {
    let fixture = Fixture::new(44_100);
    fixture.check_landing(SEEK);
    let mut decoder = fixture.open();
    decoder.seek(Time::from_samples(SEEK, RATE)).unwrap();
    assert!(
        !decoder.counted_from_origin,
        "the header selects packet seeking"
    );
    assert_reference(&mut decoder, &fixture);
}

#[test]
fn late_seek_already_discovered_rate_uses_counted_origin() {
    let fixture = Fixture::new(44_100);
    let mut decoder = fixture.open();
    while decoder.decoder.rate() == RATE {
        decoder.next_chunk().unwrap().unwrap();
    }
    assert_eq!(decoder.decoder.rate(), 44_100);
    decoder.seek(Time::from_samples(SEEK, RATE)).unwrap();
    assert!(decoder.counted_from_origin);
    assert_reference(&mut decoder, &fixture);
}

#[test]
fn late_seek_same_rate_control_keeps_packet_seeking() {
    let fixture = Fixture::new(RATE);
    fixture.check_landing(SEEK);
    let mut decoder = fixture.open();
    decoder.seek(Time::from_samples(SEEK, RATE)).unwrap();
    assert!(!decoder.counted_from_origin);
    assert_reference(&mut decoder, &fixture);
    assert!(!decoder.counted_from_origin);
}

#[test]
fn late_seek_latest_target_and_cancel_before_first_frame_preserve_reference() {
    let fixture = Fixture::new(44_100);
    let mut decoder = fixture.open();
    decoder.seek(Time::from_samples(100_000, RATE)).unwrap();
    decoder.seek(Time::from_samples(SEEK, RATE)).unwrap();
    assert!(matches!(
        decoder.next_chunk_interruptible(|| true),
        Err(MediaError::Cancelled)
    ));
    assert_reference(&mut decoder, &fixture);
}
