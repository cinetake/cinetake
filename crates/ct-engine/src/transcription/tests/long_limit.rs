//! The long budget admits complete sources beyond 600 seconds only when asked for.
use ct_model::Time;

use super::super::source::{crop_frames, crop_frames_with_limit, read_complete_with_limit};
use super::super::*;
use super::request_limit::{Complete, ORIGIN, clock};
use super::{segment, timing};

/// Twenty minutes at 16 kHz.
const TWENTY_MINUTES: u64 = 19_200_000;

#[test]
fn long_budget_is_explicit_and_keeps_the_older_caps() {
    assert_eq!(RequestLimit::Long7200.frames(), MAX_LONG_FRAMES);
    assert_eq!(RequestLimit::Long7200.source_frames(), MAX_LONG_FRAMES);
    assert_eq!(MAX_LONG_FRAMES, 2 * 60 * 60 * 16_000);
    for limit in [RequestLimit::Standard60, RequestLimit::Extended600] {
        assert_eq!(limit.source_frames(), MAX_SOURCE_FRAMES);
    }
    assert_eq!(RequestLimit::default(), RequestLimit::Standard60);
}

#[test]
fn a_twenty_minute_source_needs_the_long_budget() {
    let end = Time(ORIGIN.ticks() + TWENTY_MINUTES as i64 * 44_100);
    let mut extended = Complete::new(TWENTY_MINUTES);
    assert!(matches!(
        read_complete_with_limit(
            &mut extended,
            ORIGIN..end,
            RequestLimit::Extended600,
            &|| false
        ),
        Err(Error::FrameLimit)
    ));

    let mut reader = Complete::new(TWENTY_MINUTES);
    let audio =
        read_complete_with_limit(&mut reader, ORIGIN..end, RequestLimit::Long7200, &|| false)
            .unwrap();
    assert_eq!(audio.frames, TWENTY_MINUTES);
    assert_eq!(audio.source_frames, 0..TWENTY_MINUTES);
    assert_eq!(reader.eof_calls, 2, "drain and stable EOF stay mandatory");
    audio.validate_with_limit(RequestLimit::Long7200).unwrap();
    // The same preparation never passes as one extended request.
    assert!(matches!(
        audio.validate_with_limit(RequestLimit::Extended600),
        Err(Error::ExtendedRequestFrameLimit)
    ));

    // A segment past the first ten minutes maps to its exact source time.
    let late = 15 * 60 * 16_000;
    let cues = admit_segments_with_limit(
        &[segment(late, late + 16_000, "late words")],
        &audio,
        clock(&audio),
        RequestLimit::Long7200,
    )
    .unwrap();
    assert_eq!(cues.len(), 1);
    assert_eq!(cues[0].start, Time(late * 44_100));
    assert_eq!(cues[0].end, Time((late + 16_000) * 44_100));
    assert!(matches!(
        admit_segments_with_limit(&[], &audio, clock(&audio), RequestLimit::Extended600),
        Err(Error::ExtendedRequestFrameLimit)
    ));
}

#[test]
fn crop_membership_caps_the_complete_source_by_budget() {
    let crop = Time::ZERO..Time(44_100);
    let long = timing(0, MAX_LONG_FRAMES);
    assert!(matches!(
        crop_frames(&long, &crop),
        Err(Error::CoverageMismatch)
    ));
    assert_eq!(
        crop_frames_with_limit(&long, &crop, RequestLimit::Long7200).unwrap(),
        0..1
    );
    assert!(matches!(
        crop_frames_with_limit(
            &timing(0, MAX_LONG_FRAMES + 1),
            &crop,
            RequestLimit::Long7200
        ),
        Err(Error::CoverageMismatch)
    ));
}
