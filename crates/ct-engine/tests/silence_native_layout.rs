//! Audible native channels must not become source silence through downmixing.

#[path = "silence_native_layout/fixture.rs"]
mod fixture;

use ct_audio::silence::SilenceSettings;
use ct_engine::silence_analysis::{AnalysisError, Limits, Request, Source, analyze};
use ct_media::{AudioDecodePolicy, AudioDecoder};

fn request(fixture: &fixture::Fixture) -> Request {
    Request {
        source: Source {
            path: fixture.path.clone(),
            stream_index: None,
        },
        settings: SilenceSettings {
            threshold_db: -60.0,
            window_frames: 480,
            minimum_frames: 4_800,
            keep_start_frames: 0,
            keep_end_frames: 0,
        },
        limits: Limits {
            max_frames: 48_000,
            max_candidates: 10,
        },
    }
}

fn decoded_peak(fixture: &fixture::Fixture, policy: AudioDecodePolicy) -> (f32, Option<bool>) {
    let mut decoder =
        AudioDecoder::open_with_policy(&fixture.path, None, 48_000, 2, policy).unwrap();
    let mut peak = 0.0_f32;
    let mut frames = 0;
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        frames += chunk.samples.len() / 2;
        for sample in chunk.samples {
            peak = peak.max(sample.abs());
        }
    }
    assert_eq!(frames, 48_000);
    (
        peak,
        decoder
            .timing_evidence()
            .map(|evidence| evidence.mono_stereo_only),
    )
}

#[test]
fn surround_antiphase_downmix_cannot_be_accepted_as_source_silence() {
    // Native FL/FR activity cancels the scaled FC channel in the stereo matrix.
    let fixture = fixture::Fixture::new(0x7, &[0.25, 0.25, -0.25 * std::f32::consts::SQRT_2]);
    assert_rejected_downmix(&fixture, true);
}

#[test]
fn exotic_one_and_two_channel_layouts_cannot_masquerade_as_mono_or_stereo() {
    // Channel count alone must not label nonstandard speaker layouts as canonical.
    // FFmpeg may preserve LFE in its mono fallback; cancellation is proved above.
    for (mask, amplitudes) in [(0x8, vec![0.25]), (0xC, vec![0.0, 0.25])] {
        let fixture = fixture::Fixture::new(mask, &amplitudes);
        assert_rejected_downmix(&fixture, false);
    }
}

fn assert_rejected_downmix(fixture: &fixture::Fixture, cancels: bool) {
    let (peak, safe) = decoded_peak(fixture, AudioDecodePolicy::RequireContinuousTiming);
    if cancels {
        assert!(
            peak < 0.000_01,
            "counterexample must actually cancel: {peak}"
        );
    }
    assert_eq!(safe, Some(false));
    let (tolerant_peak, evidence) = decoded_peak(fixture, AudioDecodePolicy::Tolerant);
    assert_eq!(tolerant_peak, peak, "playback conversion remains unchanged");
    assert_eq!(evidence, None);
    assert!(matches!(
        analyze(&request(fixture), &|| false),
        Err(AnalysisError::UnsupportedChannelLayout)
    ));
}

#[test]
fn canonical_mono_and_opposite_polarity_stereo_stay_supported() {
    for (mask, amplitudes) in [(0x4, vec![0.25]), (0x3, vec![0.25, -0.25])] {
        let fixture = fixture::Fixture::new(mask, &amplitudes);
        let (peak, safe) = decoded_peak(&fixture, AudioDecodePolicy::RequireContinuousTiming);
        assert!(peak >= 0.249);
        assert_eq!(safe, Some(true));
        let report = analyze(&request(&fixture), &|| false).unwrap();
        assert!(report.timing.mono_stereo_only);
        assert!(report.candidates.is_empty());
    }
}
