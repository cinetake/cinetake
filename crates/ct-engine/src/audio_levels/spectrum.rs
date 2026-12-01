//! Compact visual spectra; raw DSP amplitude remains a separate f64 contract.

use super::{BUCKET_FRAMES, EnvelopeWindow, SAMPLE_RATE, StereoEnvelope};

// The cache admits one complete mixer bucket per DSP hop. Changing either clock
// requires an explicit aggregation/publication redesign, not silent zero spectra.
const _: () = {
    assert!(SAMPLE_RATE == ct_audio::spectrum::SAMPLE_RATE);
    assert!(BUCKET_FRAMES == ct_audio::spectrum::HOP_FRAMES);
    assert!(ct_audio::spectrum::FIRST_END_FRAME.is_multiple_of(BUCKET_FRAMES as u64));
};

pub(crate) const FIRST_SPECTRUM_BUCKET: usize =
    ct_audio::spectrum::FIRST_END_FRAME as usize / BUCKET_FRAMES;

const EDGES: [usize; 33] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 17, 21, 26, 32, 40, 50, 62, 77, 96, 119, 148, 184,
    228, 284, 352, 437, 543, 674, 836, 1025,
];

const _: () = {
    assert!(EDGES[0] == 0);
    assert!(EDGES[32] == ct_audio::spectrum::BINS);
    let mut band = 0;
    while band < 32 {
        assert!(EDGES[band] < EDGES[band + 1]);
        band += 1;
    }
};

/// Fixed log-magnitude visual codes, left/right independently. Zero means exact
/// silence; positive codes span the clipped [-96,+24] dB visual range.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SpectrumBands(pub [[u16; 32]; 2]);

impl SpectrumBands {
    /// Unit display heights, not decoded linear amplitude or integrated loudness.
    /// Even the smallest positive code remains distinct from exact silence.
    pub fn normalized(self) -> [[f32; 32]; 2] {
        self.0
            .map(|channel| channel.map(|code| f32::from(code) / 65_535.0))
    }

    pub(super) fn from_amplitudes(values: &[[f64; ct_audio::spectrum::BINS]; 2]) -> Self {
        Self(std::array::from_fn(|channel| {
            std::array::from_fn(|band| {
                let peak = values[channel][EDGES[band]..EDGES[band + 1]]
                    .iter()
                    .copied()
                    .fold(0.0_f64, f64::max);
                encode(peak)
            })
        }))
    }
}

fn encode(amplitude: f64) -> u16 {
    if amplitude == 0.0 {
        return 0;
    }
    let unit = ((20.0 * amplitude.log10() + 96.0) / 120.0).clamp(0.0, 1.0);
    1 + (unit * 65_534.0).round() as u16
}

/// One retained payload; no separate peak or signed-envelope history is needed.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub(crate) struct SpectrumBucket {
    pub envelope: StereoEnvelope,
    pub bands: SpectrumBands,
}

/// A coherent completed waveform window and the latest aligned visual spectrum.
/// `bands: None` is known startup before frame 2400, never Pending or measured zero.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpectrumSnapshot {
    pub window: EnvelopeWindow,
    pub bands: Option<SpectrumBands>,
}

#[cfg(test)]
mod tests;
