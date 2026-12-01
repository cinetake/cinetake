//! A playback endpoint's speaker channels become the recorded stereo pair.

use cpal::FromSample;

use super::to_stereo;

const SIDE: f32 = std::f32::consts::FRAC_1_SQRT_2;
// Per channel: (gain into left, gain into right).
const QUAD: &[(f32, f32)] = &[(1.0, 0.0), (0.0, 1.0), (SIDE, 0.0), (0.0, SIDE)];
const FIVE_ONE: &[(f32, f32)] = &[
    (1.0, 0.0),
    (0.0, 1.0),
    (SIDE, SIDE),
    (0.0, 0.0),
    (SIDE, 0.0),
    (0.0, SIDE),
];
const SEVEN_ONE: &[(f32, f32)] = &[
    (1.0, 0.0),
    (0.0, 1.0),
    (SIDE, SIDE),
    (0.0, 0.0),
    (SIDE, 0.0),
    (0.0, SIDE),
    (SIDE, 0.0),
    (0.0, SIDE),
];

fn gains(channels: usize) -> Option<&'static [(f32, f32)]> {
    match channels {
        4 => Some(QUAD),
        6 => Some(FIVE_ONE),
        8 => Some(SEVEN_ONE),
        _ => None,
    }
}

/// Whether [`speakers_to_stereo`] mixes this many channels, so that its sum can
/// exceed full scale and needs a [`DownmixLimiter`].
pub(super) fn mixes(channels: usize) -> bool {
    gains(channels).is_some()
}

/// Downmixes a playback endpoint's speaker channels (WAVEFORMATEXTENSIBLE order)
/// to interleaved stereo. Quad (FL FR BL BR), 5.1 (FL FR FC LFE SL SR) and 7.1
/// (FL FR FC LFE BL BR SL SR) keep the centre and surrounds at -3 dB on their side
/// and leave out the LFE; other channel counts convert like [`to_stereo`]. Front
/// channels keep their level, so stereo content played on a surround endpoint
/// records unchanged. Loud surround content sums beyond full scale (FL 0.6, FC 0.6
/// and SL 0.3 give 1.24, an upmix that copies the fronts to the surrounds 1.7 times
/// the front); a [`DownmixLimiter`] brings it back.
pub(super) fn speakers_to_stereo<T>(data: &[T], channels: usize) -> Vec<f32>
where
    T: Copy,
    f32: FromSample<T>,
{
    let Some(gains) = gains(channels) else {
        return to_stereo(data, channels);
    };
    let mut out = Vec::with_capacity(data.len() / channels * 2);
    for frame in data.chunks_exact(channels) {
        let (mut l, mut r) = (0.0, 0.0);
        for (&sample, &(left, right)) in frame.iter().zip(gains) {
            let value = f32::from_sample_(sample);
            l += value * left;
            r += value * right;
        }
        out.push(l);
        out.push(r);
    }
    out
}

/// Time constant of the gain recovery after a reduction, in seconds.
const RELEASE_SECONDS: f32 = 0.3;

/// Keeps a speaker downmix within full scale without flattening its waveform. A
/// frame that would exceed full scale lowers the gain at once, just enough for that
/// frame to reach full scale; the gain then recovers slowly towards unity. A loud
/// passage is turned down as a whole instead of being clipped wave by wave, and
/// content that stays within full scale (all stereo content on a surround endpoint)
/// passes bit for bit. One limiter serves one stream, continuous across blocks.
pub(super) struct DownmixLimiter {
    gain: f32,
    /// Per frame, the remaining gain reduction shrinks by this factor.
    release: f32,
}

impl DownmixLimiter {
    /// `rate` is the rate of the stereo frames it limits.
    pub(super) fn new(rate: u32) -> Self {
        Self {
            gain: 1.0,
            release: (-1.0 / (RELEASE_SECONDS * rate.max(1) as f32)).exp(),
        }
    }

    /// Limits interleaved stereo in place.
    pub(super) fn apply(&mut self, samples: &mut [f32]) {
        for frame in samples.as_chunks_mut::<2>().0 {
            self.gain = 1.0 - (1.0 - self.gain) * self.release;
            let peak = frame[0].abs().max(frame[1].abs());
            if peak.is_finite() && peak * self.gain > 1.0 {
                self.gain = 1.0 / peak;
            }
            for sample in frame {
                // The clamp only absorbs the rounding of `1.0 / peak`.
                *sample = (*sample * self.gain).clamp(-1.0, 1.0);
            }
        }
    }
}

#[cfg(test)]
#[path = "downmix/tests.rs"]
mod tests;
