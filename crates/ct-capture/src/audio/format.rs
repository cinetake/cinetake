//! Keep the selected native PCM format when choosing the typed input callback.

use cpal::{FromSample, SampleFormat, SizedSample};
use crossbeam_channel::Sender;

use super::{AudioBlock, AudioCaptureError, CallbackSignals, StreamPlan};
use crate::RecordingClock;

pub(super) fn build(
    device: &cpal::Device,
    config: cpal::SupportedStreamConfig,
    tx: Sender<AudioBlock>,
    signals: CallbackSignals,
    clock: RecordingClock,
    plan: StreamPlan,
) -> Result<cpal::Stream, AudioCaptureError> {
    let format = config.sample_format();
    dispatch(
        format,
        NativeBuilder {
            device,
            channels: config.channels() as usize,
            config: config.config(),
            tx,
            signals,
            clock,
            plan,
        },
    )
}

struct NativeBuilder<'a> {
    device: &'a cpal::Device,
    config: cpal::StreamConfig,
    channels: usize,
    tx: Sender<AudioBlock>,
    signals: CallbackSignals,
    clock: RecordingClock,
    plan: StreamPlan,
}

trait InputBuilder: Sized {
    type Stream;

    fn build<T>(self) -> Result<Self::Stream, AudioCaptureError>
    where
        T: SizedSample,
        f32: FromSample<T>;
}

impl InputBuilder for NativeBuilder<'_> {
    type Stream = cpal::Stream;

    fn build<T>(self) -> Result<Self::Stream, AudioCaptureError>
    where
        T: SizedSample,
        f32: FromSample<T>,
    {
        super::build::<T>(
            self.device,
            self.config,
            self.channels,
            self.tx,
            self.signals,
            self.clock,
            self.plan,
        )
    }
}

fn dispatch<B: InputBuilder>(
    format: SampleFormat,
    builder: B,
) -> Result<B::Stream, AudioCaptureError> {
    match format {
        SampleFormat::F32 => builder.build::<f32>(),
        SampleFormat::I16 => builder.build::<i16>(),
        SampleFormat::I32 => builder.build::<i32>(),
        SampleFormat::U16 => builder.build::<u16>(),
        SampleFormat::I8 => builder.build::<i8>(),
        SampleFormat::I24 => builder.build::<cpal::I24>(),
        SampleFormat::I64 => builder.build::<i64>(),
        SampleFormat::U8 => builder.build::<u8>(),
        SampleFormat::U24 => builder.build::<cpal::U24>(),
        SampleFormat::U32 => builder.build::<u32>(),
        SampleFormat::U64 => builder.build::<u64>(),
        SampleFormat::F64 => builder.build::<f64>(),
        other => Err(AudioCaptureError::Device(format!(
            "unsupported sample format {other:?}"
        ))),
    }
}

#[cfg(test)]
#[path = "format/tests.rs"]
mod tests;
