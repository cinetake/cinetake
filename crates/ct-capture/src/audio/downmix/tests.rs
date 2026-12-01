//! Generated speaker frames only; no audio endpoint is opened.

use super::*;

const RATE: u32 = 48_000;
/// Callback size of a typical shared-mode endpoint (10 ms).
const BLOCK: usize = 480;

/// `seconds` of a 220 Hz tone on 5.1 channels; `levels` gives each channel's peak.
fn five_one(levels: [f32; 6], seconds: f32) -> Vec<f32> {
    let frames = (RATE as f32 * seconds) as usize;
    (0..frames)
        .flat_map(|i| {
            let wave = (i as f32 * 220.0 * std::f32::consts::TAU / RATE as f32).sin();
            levels.map(|level| level * wave)
        })
        .collect()
}

/// Downmixes and limits like a loopback stream: block by block, one limiter.
fn record(speakers: &[f32], limiter: &mut DownmixLimiter) -> Vec<f32> {
    speakers
        .chunks(6 * BLOCK)
        .flat_map(|block| {
            let mut stereo = speakers_to_stereo(block, 6);
            limiter.apply(&mut stereo);
            stereo
        })
        .collect()
}

#[test]
fn stereo_content_on_a_surround_endpoint_passes_bit_for_bit() {
    let speakers = five_one([0.99, -0.99, 0.0, 0.0, 0.0, 0.0], 1.0);
    let recorded = record(&speakers, &mut DownmixLimiter::new(RATE));
    assert_eq!(recorded, speakers_to_stereo(&speakers, 6));
    assert!(mixes(6) && mixes(8) && mixes(4));
    assert!(!mixes(2) && !mixes(1) && !mixes(3));
}

#[test]
fn loud_surround_content_is_turned_down_instead_of_clipped() {
    // FL 0.6, FC 0.6 and SL 0.3 sum to 1.24 on the left; an upmix that copies the
    // fronts to the surrounds sums to 1.7 times the front.
    for levels in [
        [0.6, 0.0, 0.6, 0.0, 0.3, 0.0],
        [0.8, 0.8, 0.0, 0.0, 0.8, 0.8],
    ] {
        let speakers = five_one(levels, 1.0);
        let raw = speakers_to_stereo(&speakers, 6);
        let recorded = record(&speakers, &mut DownmixLimiter::new(RATE));
        assert_eq!(recorded.len(), raw.len());
        assert!(
            recorded.iter().all(|s| s.abs() <= 1.0),
            "{levels:?}: beyond full scale"
        );
        // After the first cycle the waveform is only scaled: its gain against the
        // unlimited sum stays (nearly) constant. A hard clip keeps small values at
        // unity and flattens the crests, a spread of about 20 % or more.
        let onset = 2 * RATE as usize / 100;
        let ratios: Vec<f32> = recorded[onset..]
            .iter()
            .zip(&raw[onset..])
            .filter(|(_, raw)| raw.abs() > 0.2)
            .map(|(recorded, raw)| recorded / raw)
            .collect();
        let (low, high) = ratios.iter().fold((f32::MAX, f32::MIN), |(low, high), r| {
            (low.min(*r), high.max(*r))
        });
        assert!(
            high - low < 0.01,
            "{levels:?}: the waveform was reshaped (gain {low}..{high})"
        );
        // Turned down only as far as needed: it still peaks near full scale, far
        // above a fixed -7.7 dB downmix normalization.
        let peak = recorded[onset..].iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak > 0.98, "{levels:?}: peak {peak}");
    }
}

#[test]
fn the_gain_recovers_after_a_loud_passage() {
    let mut limiter = DownmixLimiter::new(RATE);
    let loud = five_one([0.6, 0.6, 0.6, 0.0, 0.3, 0.3], 0.5);
    assert!(record(&loud, &mut limiter).iter().all(|s| s.abs() <= 1.0));
    // Quiet dialogue afterwards: after a few seconds it records at its own level.
    let quiet = five_one([0.0, 0.0, 0.5, 0.0, 0.0, 0.0], 3.0);
    let recorded = record(&quiet, &mut limiter);
    let raw = speakers_to_stereo(&quiet, 6);
    let tail = recorded.len() - RATE as usize;
    let error = recorded[tail..]
        .iter()
        .zip(&raw[tail..])
        .map(|(a, b)| (a - b).abs())
        .fold(0.0f32, f32::max);
    assert!(error < 1e-3, "the gain did not recover: {error}");
    // Right after the loud passage it was still turned down, not switched back.
    let early = recorded[..RATE as usize / 50]
        .iter()
        .zip(&raw)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0f32, f32::max);
    assert!(early > 1e-2, "the gain jumped back at once: {early}");
}

#[test]
fn no_speaker_frame_exceeds_full_scale() {
    // Deterministic noise at full scale on every channel, 7.1 and quad as well.
    let mut state = 0x2545_f491_u32;
    let mut noise = move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        (state as f32 / u32::MAX as f32) * 2.0 - 1.0
    };
    for channels in [4, 6, 8] {
        let speakers: Vec<f32> = (0..channels * 4_800).map(|_| noise()).collect();
        let mut limiter = DownmixLimiter::new(RATE);
        for block in speakers.chunks(channels * BLOCK) {
            let mut stereo = speakers_to_stereo(block, channels);
            limiter.apply(&mut stereo);
            assert!(
                stereo.iter().all(|s| s.abs() <= 1.0),
                "{channels} channels: beyond full scale"
            );
        }
    }
}
