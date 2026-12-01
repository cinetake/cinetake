//! One typed payload vector; richer modes do not duplicate existing histories.

use ct_audio::spectrum::SpectrumAnalyzer;

use super::super::{
    BUCKET_FRAMES, LevelError, PayloadMode, SpectrumBands, SpectrumBucket, StereoEnvelope,
    StereoPeak,
};

pub(super) enum Buckets {
    Peaks(Vec<StereoPeak>),
    Waveform(Vec<StereoEnvelope>),
    Spectrum {
        values: Vec<SpectrumBucket>,
        analyzer: Box<SpectrumAnalyzer>,
    },
}

impl Buckets {
    pub(super) fn new(mode: PayloadMode) -> Self {
        match mode {
            PayloadMode::Peaks => Self::Peaks(Vec::new()),
            PayloadMode::Waveform => Self::Waveform(Vec::new()),
            PayloadMode::Spectrum => Self::Spectrum {
                values: Vec::new(),
                analyzer: Box::new(SpectrumAnalyzer::new()),
            },
        }
    }

    pub(super) fn len(&self) -> usize {
        match self {
            Self::Peaks(values) => values.len(),
            Self::Waveform(values) => values.len(),
            Self::Spectrum { values, .. } => values.len(),
        }
    }

    #[cfg(test)]
    pub(super) fn capacity(&self) -> usize {
        match self {
            Self::Peaks(values) => values.capacity(),
            Self::Waveform(values) => values.capacity(),
            Self::Spectrum { values, .. } => values.capacity(),
        }
    }

    pub(super) fn peak(&self, index: usize) -> Option<StereoPeak> {
        match self {
            Self::Peaks(values) => values.get(index).copied(),
            Self::Waveform(values) => values.get(index).copied().map(StereoEnvelope::peak),
            Self::Spectrum { values, .. } => values.get(index).map(|value| value.envelope.peak()),
        }
    }

    pub(super) fn envelope(&self, index: usize) -> Option<StereoEnvelope> {
        match self {
            Self::Peaks(_) => None,
            Self::Waveform(values) => values.get(index).copied(),
            Self::Spectrum { values, .. } => values.get(index).map(|value| value.envelope),
        }
    }

    pub(super) fn spectrum(&self, index: usize) -> Option<SpectrumBucket> {
        match self {
            Self::Spectrum { values, .. } => values.get(index).copied(),
            _ => None,
        }
    }

    pub(super) fn reserve(&mut self, limit: usize) -> Result<(), LevelError> {
        match self {
            Self::Peaks(values) => reserve(values, limit),
            Self::Waveform(values) => reserve(values, limit),
            Self::Spectrum { values, .. } => reserve(values, limit),
        }
    }

    pub(super) fn push(&mut self, samples: &[f32; BUCKET_FRAMES * 2]) -> Result<(), LevelError> {
        match self {
            Self::Peaks(values) => {
                let mut peak = [0.0_f32; 2];
                for frame in samples.as_chunks::<2>().0 {
                    for (maximum, sample) in peak.iter_mut().zip(frame) {
                        if !sample.is_finite() {
                            return Err(LevelError::NonFiniteSamples);
                        }
                        *maximum = (*maximum).max(sample.abs());
                    }
                }
                values.push(StereoPeak(peak));
            }
            Self::Waveform(values) => values.push(envelope(samples)?),
            Self::Spectrum { values, analyzer } => {
                // Full finite validation precedes any FFT state advance. The
                // outer cache reserves payload space before rendering this block.
                let envelope = envelope(samples)?;
                let mut bands = SpectrumBands::default();
                debug_assert_eq!(analyzer.position(), (values.len() * BUCKET_FRAMES) as u64);
                let end = ((values.len() + 1) * BUCKET_FRAMES) as u64;
                let mut emissions = 0;
                analyzer
                    .push(samples, |frame| {
                        debug_assert_eq!(emissions, 0, "one DSP hop per canonical bucket");
                        debug_assert_eq!(frame.end_frame, end);
                        emissions += 1;
                        bands = SpectrumBands::from_amplitudes(&frame.amplitudes);
                    })
                    .expect("finite canonical buckets stay within the bounded FFT counter");
                debug_assert_eq!(
                    emissions,
                    usize::from(end >= ct_audio::spectrum::FIRST_END_FRAME)
                );
                values.push(SpectrumBucket { envelope, bands });
            }
        }
        Ok(())
    }
}

fn envelope(samples: &[f32; BUCKET_FRAMES * 2]) -> Result<StereoEnvelope, LevelError> {
    let first = [samples[0], samples[1]];
    let mut value = StereoEnvelope {
        min: first,
        max: first,
    };
    for frame in samples.as_chunks::<2>().0 {
        for (channel, sample) in frame.iter().enumerate() {
            if !sample.is_finite() {
                return Err(LevelError::NonFiniteSamples);
            }
            value.min[channel] = value.min[channel].min(*sample);
            value.max[channel] = value.max[channel].max(*sample);
        }
    }
    Ok(value)
}

fn reserve<T>(values: &mut Vec<T>, limit: usize) -> Result<(), LevelError> {
    if values.len() == values.capacity() {
        let next = values.capacity().saturating_mul(2).max(16).min(limit);
        values
            .try_reserve_exact(next - values.len())
            .map_err(|_| LevelError::Allocation)?;
    }
    Ok(())
}
