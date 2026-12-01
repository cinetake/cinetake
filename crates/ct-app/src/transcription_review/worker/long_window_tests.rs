//! Window boundaries of long sources; no native recognition runs here.
use super::*;

const MAX: usize = 9_600_000;

fn covers(windows: &[Range<usize>], len: usize, max: usize) {
    assert_eq!(windows.first().unwrap().start, 0);
    assert_eq!(windows.last().unwrap().end, len);
    for pair in windows.windows(2) {
        assert_eq!(pair[0].end, pair[1].start, "contiguous: {windows:?}");
    }
    for window in windows {
        assert!(!window.is_empty() && window.len() <= max, "{window:?}");
    }
}

#[test]
fn a_short_source_is_one_window() {
    let pcm = vec![1000_i16; MAX];
    let windows = long_windows(&pcm, MAX, WINDOW_SEARCH);
    assert_eq!(windows.len(), 1);
    assert_eq!(windows[0], 0..MAX);
}

#[test]
fn cuts_fall_in_the_quietest_part_before_each_limit() {
    // Twenty-five minutes of steady tone with one short pause shortly before
    // each ten-minute limit and a decoy pause before the search region.
    let len = 25 * 60 * 16_000;
    let mut pcm: Vec<i16> = (0..len)
        .map(|index| if index % 2 == 0 { 8_000 } else { -8_000 })
        .collect();
    let mut quiet = |range: Range<usize>| pcm[range].fill(0);
    let first_gap = 9 * 60 * 16_000 + 30 * 16_000; // 9:30
    quiet(first_gap..first_gap + 8_000);
    quiet(5 * 60 * 16_000..5 * 60 * 16_000 + 16_000); // 5:00, outside the search
    let windows = long_windows(&pcm, MAX, WINDOW_SEARCH);
    covers(&windows, len, MAX);
    assert_eq!(windows.len(), 3);
    let cut = windows[0].end;
    assert!(
        (first_gap..first_gap + 8_000).contains(&cut),
        "the first cut {cut} lies in the pause at {first_gap}"
    );
    // Without a pause the second window still ends within its search region.
    let second_limit = cut + MAX;
    assert!((second_limit - WINDOW_SEARCH..=second_limit).contains(&windows[1].end));
}

#[test]
fn silence_cuts_as_late_as_possible() {
    let len = MAX + 5 * 16_000;
    let pcm = vec![0_i16; len];
    let windows = long_windows(&pcm, MAX, WINDOW_SEARCH);
    covers(&windows, len, MAX);
    assert_eq!(windows.len(), 2);
    assert_eq!(windows[0].end, MAX - QUIET_FRAME / 2);
}

#[test]
fn two_hours_split_into_at_least_twelve_bounded_windows() {
    let len = 2 * 60 * 60 * 16_000;
    let pcm: Vec<i16> = (0..len).map(|index| ((index * 7) % 2_000) as i16).collect();
    let windows = long_windows(&pcm, MAX, WINDOW_SEARCH);
    covers(&windows, len, MAX);
    assert!((12..=14).contains(&windows.len()), "{}", windows.len());
}

#[test]
fn a_long_report_maps_late_segments_and_saves_no_transcript() {
    use ct_media::{AudioTimingEvidence, AudioTimingPrecision};
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("owned-source");
    std::fs::write(&path, b"long admission fixture, no native inference").unwrap();
    // Eleven minutes at 16 kHz: beyond one extended request and the saved format.
    let frames = 11 * 60 * 16_000_u64;
    let end = Time(frames as i64 * 44_100);
    let request = Request {
        runtime: RuntimeConfig::installed_profile(
            backend::ModelProfile::LargeV3TurboQ8,
            path.clone(),
            path.clone(),
        )
        .unwrap(),
        path,
        stream: 0,
        language: Language::English,
        crop: Time::ZERO..end,
        clock: ClipClock {
            start: Time::ZERO,
            source_in: Time::ZERO,
            duration: end,
            speed_ppm: 1_000_000,
        },
        limit: RequestLimit::Long7200,
    };
    let audio = PreparedAudio {
        pcm16: vec![0; frames as usize],
        origin: Time::ZERO,
        frames,
        source_timing: AudioTimingEvidence {
            origin: Time::ZERO,
            end,
            output_frames: frames,
            precision: AudioTimingPrecision::Exact,
            mono_stereo_only: true,
        },
        source_frames: 0..frames,
        requested_crop: Time::ZERO..end,
    };
    let late = 10 * 60 * 16_000 + 8_000; // 10:00.5, in the second window
    let segments = [RawSegment {
        start_sample: late,
        end_sample: late + 16_000,
        text: "after ten minutes".into(),
    }];
    let cancel = AtomicBool::new(false);
    let source = source_identity::SourcePin::open(&request.path, &cancel).unwrap();
    let report = admitted_report(&request, &source, &audio, &segments, &cancel).unwrap();
    assert_eq!(report.cues.len(), 1);
    assert_eq!(report.cues[0].start, Time(late * 44_100));
    assert_eq!(report.cues[0].text, "after ten minutes");
    assert!(
        report.analysis.is_none(),
        "the project format saves at most 600 s"
    );

    // The same audio under the profile's own budget is refused, not truncated.
    let mut extended = request.clone();
    extended.limit = RequestLimit::Extended600;
    assert!(admitted_report(&extended, &source, &audio, &segments, &cancel).is_err());
}
