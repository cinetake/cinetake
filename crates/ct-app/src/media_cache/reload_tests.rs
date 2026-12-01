use super::*;

mod budget;
mod lifecycle;
mod metadata;
mod rotation;
mod support;
mod writers;

use support::*;

#[test]
fn equal_stamp_refresh_recomputes_thumbnail_and_each_waveform_and_survives_reopen() {
    let fixture = Fixture::new();
    let old = fixture.cache();
    old.waveform(&fixture.source, 1, 100, || waveform(7))
        .unwrap();
    old.waveform(&fixture.source, 2, 100, || waveform(8))
        .unwrap();
    old.thumbnail(&fixture.source, Time::ZERO, [2, 1], || image(20))
        .unwrap();
    fixture.rewrite_equal_stamp();
    let current = fixture.cache();
    let ticket = current.refresh_ticket(&fixture.source);
    let first = current
        .waveform_with_ticket(&fixture.source, 1, 100, Some(&ticket), || waveform(9))
        .unwrap();
    let second = current
        .waveform_with_ticket(&fixture.source, 2, 100, Some(&ticket), || waveform(10))
        .unwrap();
    let frame = current
        .thumbnail_stream_with_ticket(
            &fixture.source,
            None,
            Time::ZERO,
            [2, 1],
            Some(&ticket),
            || image(30),
        )
        .unwrap();
    let reopened = fixture.cache();
    let saved = reopened
        .waveform(&fixture.source, 1, 100, || {
            panic!("fresh first stream persisted")
        })
        .unwrap();
    let saved_second = reopened
        .waveform(&fixture.source, 2, 100, || {
            panic!("sibling stream persisted")
        })
        .unwrap();
    let saved_image = reopened
        .thumbnail(&fixture.source, Time::ZERO, [2, 1], || {
            panic!("fresh pixels persisted")
        })
        .unwrap();
    assert_eq!(
        (first.peaks[0], second.peaks[0], frame.rgba[0]),
        (9, 10, 30)
    );
    assert_eq!(
        (saved.peaks[0], saved_second.peaks[0], saved_image.rgba[0]),
        (9, 10, 30)
    );
}
