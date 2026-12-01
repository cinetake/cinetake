//! Error-bearing opt-in over the same block/latency/flush measurement semantics.
use super::*;
use crate::mixer::CheckedMixError;

impl Measurement {
    pub(crate) fn new_checked(
        noise: Option<f32>,
        shaping: Shaping,
    ) -> Result<Self, CheckedMixError> {
        Ok(Self {
            meter: LoudnessMeter::new_checked(ANALYSIS_CHANNELS as u32, ANALYSIS_RATE)
                .map_err(CheckedMixError::Source)?,
            channels: shaping.channels,
            denoiser: noise.filter(|amount| *amount > 0.0).map(Denoiser::new),
            equalizer: Self::equalizer(shaping),
            block: Vec::with_capacity(Denoiser::FRAME * 2),
            shaped: Vec::new(),
            input: 0,
            measured: 0,
            skip: Denoiser::LATENCY,
        })
    }

    pub(crate) fn add_checked(
        &mut self,
        samples: &[f32],
        observe: &mut impl FnMut(&[f32]) -> Result<(), CheckedMixError>,
    ) -> Result<(), CheckedMixError> {
        observe(samples)?;
        if self.passes_through() {
            return self
                .meter
                .add_checked(samples)
                .map_err(CheckedMixError::Source);
        }
        if self.denoiser.is_none() {
            self.shape(samples);
            observe(&self.shaped)?; // actual DSP output
            return self
                .meter
                .add_checked(&self.shaped)
                .map_err(CheckedMixError::Source);
        }
        for frame in samples.as_chunks::<2>().0 {
            if self.add_block_input(frame) {
                self.process_checked(observe)?;
            }
        }
        Ok(())
    }

    fn process_checked(
        &mut self,
        observe: &mut impl FnMut(&[f32]) -> Result<(), CheckedMixError>,
    ) -> Result<(), CheckedMixError> {
        let Some(denoiser) = &mut self.denoiser else {
            return Ok(());
        };
        self.block.resize(Denoiser::FRAME * 2, 0.0);
        observe(&self.block)?;
        denoiser.process_block(&mut self.block);
        if let Some(equalizer) = &mut self.equalizer {
            equalizer.process(&mut self.block);
        }
        observe(&self.block)?; // actual DSP output, including discarded latency
        let skip = self.skip.min(Denoiser::FRAME);
        self.skip -= skip;
        let count = (Denoiser::FRAME - skip).min(self.input - self.measured);
        self.meter
            .add_checked(&self.block[skip * 2..(skip + count) * 2])
            .map_err(CheckedMixError::Source)?;
        self.measured += count;
        self.block.clear();
        Ok(())
    }

    pub(crate) fn finish_checked(
        mut self,
        observe: &mut impl FnMut(&[f32]) -> Result<(), CheckedMixError>,
    ) -> Result<Loudness, CheckedMixError> {
        while self.denoiser.is_some() && self.measured < self.input {
            self.process_checked(observe)?;
        }
        observe(&[])?;
        self.meter
            .loudness_checked()
            .map_err(CheckedMixError::Source)
    }
}
