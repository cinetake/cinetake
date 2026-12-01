//! A counted rate boundary need not align with the new input sample grid.

use super::*;

#[test]
fn fractional_rate_boundary_preserves_sequential_reference() {
    let fixture = Fixture::with_prefix(44_100, 49);
    assert_reference(&mut fixture.open(), &fixture);
}

#[test]
fn fractional_rate_boundary_survives_packet_seeking_before_the_change() {
    let fixture = Fixture::with_prefix(44_100, 49);
    let mut decoder = fixture.open();
    decoder.seek(Time::from_samples(24_000, RATE)).unwrap();
    assert!(!decoder.counted_from_origin);
    assert_reference(&mut decoder, &fixture);
    assert!(!decoder.counted_from_origin);
}

#[test]
fn fractional_rate_boundary_survives_late_rate_reopening_and_cancel() {
    let fixture = Fixture::with_prefix(44_100, 49);
    fixture.check_landing(SEEK);
    let mut decoder = fixture.open();
    decoder.seek(Time::from_samples(100_000, RATE)).unwrap();
    decoder.seek(Time::from_samples(SEEK, RATE)).unwrap();
    let mut checks = 0;
    assert!(matches!(
        decoder.next_chunk_interruptible(|| {
            checks += 1;
            checks == 8
        }),
        Err(MediaError::Cancelled)
    ));
    assert!(decoder.counted_from_origin);
    assert_eq!(decoder.discard_before, Some(Time::from_samples(SEEK, RATE)));
    assert_reference(&mut decoder, &fixture);
}

#[test]
fn fractional_rate_boundary_survives_a_backward_counted_seek() {
    let fixture = Fixture::with_prefix(44_100, 49);
    let mut decoder = fixture.open();
    while decoder.decoder.rate() == RATE {
        decoder.next_chunk().unwrap().unwrap();
    }
    decoder.seek(Time::ZERO).unwrap();
    assert!(decoder.counted_from_origin);
    assert_reference(&mut decoder, &fixture);
}
