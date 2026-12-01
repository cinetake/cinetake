//! Input continuity and output sample counts for one uninterrupted conversion run.

use ct_model::{Time, time::TICKS_PER_SECOND};
use ffmpeg_next::format::{Sample, sample::Type as SampleType};
use ffmpeg_next::software::resampling;
use ffmpeg_next::util::{channel_layout::ChannelLayout, frame};

use crate::error::{MediaError, Result};

pub(super) type Key = (Sample, u64, u32);

/// A received frame whose timestamp has already advanced the input clock.
pub(super) struct Prepared {
    pub(super) frame: frame::Audio,
    pub(super) pts: Time,
}

impl Prepared {
    pub(super) fn key(&self) -> Key {
        key(&self.frame)
    }
}

pub(super) fn key(input: &frame::Audio) -> Key {
    (input.format(), input.channel_layout().bits(), input.rate())
}

pub(super) struct Produced {
    pub(super) frame: frame::Audio,
    pub(super) pts: Time,
    pub(super) end: Time,
}

pub(super) struct Resampler {
    context: resampling::Context,
    pub(super) key: Key,
    channels: u16,
    out_rate: u32,
    /// Fractional origin is retained; continuity is compared on the input grid.
    anchor: Time,
    input_start: i64,
    input_frames: i64,
    output_frames: i64,
}

impl Resampler {
    pub(super) fn new(input: &Prepared, out_rate: u32, out_channels: u16) -> Result<Self> {
        let decoded = &input.frame;
        let in_rate = decoded.rate();
        if in_rate == 0
            || out_rate == 0
            || in_rate > i32::MAX as u32
            || out_rate > i32::MAX as u32
            || out_channels == 0
        {
            return Err(MediaError::Unsupported(
                "invalid audio conversion rate or channel count".into(),
            ));
        }
        // Preserve the existing full-level mono duplication after conversion.
        let channels = if decoded.channels() == 1 {
            1
        } else {
            out_channels
        };
        let context = resampling::Context::get(
            decoded.format(),
            decoded.channel_layout(),
            in_rate,
            Sample::F32(SampleType::Packed),
            ChannelLayout::default(channels as i32),
            out_rate,
        )?;
        Ok(Self {
            context,
            key: input.key(),
            channels,
            out_rate,
            anchor: input.pts,
            input_start: nearest_sample(input.pts, in_rate)?,
            input_frames: 0,
            output_frames: 0,
        })
    }

    pub(super) fn continues(&self, input: &Prepared) -> Result<bool> {
        if self.key != input.key() {
            return Ok(false);
        }
        let next = self
            .input_start
            .checked_add(self.input_frames)
            .ok_or_else(invalid_time)?;
        Ok(nearest_sample(input.pts, self.key.2)? == next)
    }

    pub(super) fn input_end(&self) -> Result<Time> {
        offset(self.anchor, self.input_frames, self.key.2)
    }

    pub(super) fn run(&mut self, input: &Prepared) -> Result<Option<Produced>> {
        let frames = i32::try_from(input.frame.samples())
            .map_err(|_| MediaError::Unsupported("audio frame is too large".into()))?;
        let capacity = frames as u64 * u64::from(self.out_rate) / u64::from(self.key.2) + 256;
        let capacity = i32::try_from(capacity)
            .map_err(|_| MediaError::Unsupported("converted audio frame is too large".into()))?;
        let mut out = self.output_frame(capacity as usize);
        self.context.run(&input.frame, &mut out)?;
        self.input_frames = self
            .input_frames
            .checked_add(i64::from(frames))
            .ok_or_else(invalid_time)?;
        self.produced(out)
    }

    /// Drain in fixed-size chunks. A nonzero Delay does not imply emitted samples.
    pub(super) fn flush(&mut self) -> Result<Option<Produced>> {
        let mut out = self.output_frame(8192);
        self.context.flush(&mut out)?;
        self.produced(out)
    }

    fn output_frame(&self, capacity: usize) -> frame::Audio {
        let mut out = frame::Audio::new(
            Sample::F32(SampleType::Packed),
            capacity,
            ChannelLayout::default(self.channels as i32),
        );
        out.set_rate(self.out_rate);
        out
    }

    fn produced(&mut self, frame: frame::Audio) -> Result<Option<Produced>> {
        if frame.samples() == 0 {
            return Ok(None);
        }
        let pts = offset(self.anchor, self.output_frames, self.out_rate)?;
        let frames = i64::try_from(frame.samples()).map_err(|_| invalid_time())?;
        self.output_frames = self
            .output_frames
            .checked_add(frames)
            .ok_or_else(invalid_time)?;
        let end = offset(self.anchor, self.output_frames, self.out_rate)?;
        Ok(Some(Produced { frame, pts, end }))
    }
}

fn invalid_time() -> MediaError {
    MediaError::Unsupported("audio timestamp is outside the supported range".into())
}

fn nearest_sample(time: Time, rate: u32) -> Result<i64> {
    let numerator = i128::from(time.ticks()) * i128::from(rate);
    // Ties toward positive infinity preserve translation by integer samples,
    // including a negative preroll crossing zero at a half-sample origin.
    let rounded =
        (numerator + i128::from(TICKS_PER_SECOND) / 2).div_euclid(i128::from(TICKS_PER_SECOND));
    i64::try_from(rounded).map_err(|_| invalid_time())
}

/// Anchor plus total samples, avoiding a rounded Time addition for every frame.
fn offset(anchor: Time, frames: i64, rate: u32) -> Result<Time> {
    let ticks = i128::from(frames) * i128::from(TICKS_PER_SECOND);
    let delta = (ticks + i128::from(rate) / 2) / i128::from(rate);
    let result = i128::from(anchor.ticks()) + delta;
    i64::try_from(result)
        .map(Time::from_ticks)
        .map_err(|_| invalid_time())
}

#[cfg(test)]
mod tests;
