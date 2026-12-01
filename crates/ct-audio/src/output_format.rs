//! Select the preferred PCM callback without changing its clock or ring ownership.

use std::sync::Arc;

use cpal::{FromSample, SampleFormat, SizedSample};

use crate::{AudioError, Shared};

pub(super) fn build(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    format: SampleFormat,
    consumer: rtrb::Consumer<f32>,
    shared: Arc<Shared>,
) -> Result<cpal::Stream, AudioError> {
    dispatch(
        format,
        NativeBuilder {
            device,
            config,
            consumer,
            shared,
        },
    )
}

struct NativeBuilder<'a> {
    device: &'a cpal::Device,
    config: cpal::StreamConfig,
    consumer: rtrb::Consumer<f32>,
    shared: Arc<Shared>,
}

trait OutputBuilder: Sized {
    type Stream;

    fn build<T>(self) -> Result<Self::Stream, AudioError>
    where
        T: SizedSample + FromSample<f32>;
}

impl OutputBuilder for NativeBuilder<'_> {
    type Stream = cpal::Stream;

    fn build<T>(self) -> Result<Self::Stream, AudioError>
    where
        T: SizedSample + FromSample<f32>,
    {
        crate::build::<T>(self.device, self.config, self.consumer, self.shared)
    }
}

fn dispatch<B: OutputBuilder>(format: SampleFormat, builder: B) -> Result<B::Stream, AudioError> {
    match format {
        SampleFormat::F32 => builder.build::<f32>(),
        SampleFormat::I16 => builder.build::<i16>(),
        SampleFormat::U16 => builder.build::<u16>(),
        SampleFormat::I32 => builder.build::<i32>(),
        SampleFormat::I8 => builder.build::<i8>(),
        SampleFormat::I24 => builder.build::<cpal::I24>(),
        SampleFormat::I64 => builder.build::<i64>(),
        SampleFormat::U8 => builder.build::<u8>(),
        SampleFormat::U24 => builder.build::<cpal::U24>(),
        SampleFormat::U32 => builder.build::<u32>(),
        SampleFormat::U64 => builder.build::<u64>(),
        SampleFormat::F64 => builder.build::<f64>(),
        other => Err(AudioError::Device(format!(
            "unsupported sample format {other:?}"
        ))),
    }
}

pub(super) fn convert<T>(value: f32) -> T
where
    T: SizedSample + FromSample<f32>,
{
    // dasp's 24-bit wrappers do not saturate like primitive integer casts. Keep
    // their finite source amplitudes inside the representable signed range.
    // All other formats, including floating-point headroom, stay unchanged.
    let value = match T::FORMAT {
        SampleFormat::I24 | SampleFormat::U24 => value.clamp(-1.0, 8_388_607.0 / 8_388_608.0),
        _ => value,
    };
    T::from_sample(value)
}

#[cfg(test)]
mod tests;
