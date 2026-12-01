use std::cell::Cell;

use super::*;
mod endpoints;
mod fixture;
use fixture::render_contract;

struct Probe<'a> {
    calls: &'a Cell<usize>,
    fail: bool,
}

impl OutputBuilder for Probe<'_> {
    type Stream = SampleFormat;

    fn build<T>(self) -> Result<Self::Stream, AudioError>
    where
        T: SizedSample + FromSample<f32>,
    {
        self.calls.set(self.calls.get() + 1);
        if self.fail {
            return Err(AudioError::NoDevice);
        }
        Ok(T::FORMAT)
    }
}

fn selects(format: SampleFormat) {
    let calls = Cell::new(0);
    let selected = dispatch(
        format,
        Probe {
            calls: &calls,
            fail: false,
        },
    )
    .unwrap_or_else(|error| panic!("supported output PCM {format:?} was rejected: {error}"));
    assert_eq!(calls.get(), 1);
    assert_eq!(selected, format, "CPAL requests this exact T::FORMAT");
}

macro_rules! pcm_case {
    ($name:ident, $format:ident, $sample:ty, $negative:expr, $positive:expr, $silence:expr) => {
        #[test]
        fn $name() {
            selects(SampleFormat::$format);
            render_contract::<$sample>($negative, $positive, $silence);
        }
    };
}

pcm_case!(
    i8_output_preserves_format_and_ring_behavior,
    I8,
    i8,
    -64,
    64,
    0
);
pcm_case!(
    i16_output_preserves_format_and_ring_behavior,
    I16,
    i16,
    -16_384,
    16_384,
    0
);
pcm_case!(
    i24_output_preserves_format_and_ring_behavior,
    I24,
    cpal::I24,
    cpal::I24::new(-4_194_304).unwrap(),
    cpal::I24::new(4_194_304).unwrap(),
    cpal::I24::new(0).unwrap()
);
pcm_case!(
    i32_output_preserves_format_and_ring_behavior,
    I32,
    i32,
    -(1_i32 << 30),
    1_i32 << 30,
    0
);
pcm_case!(
    i64_output_preserves_format_and_ring_behavior,
    I64,
    i64,
    -(1_i64 << 62),
    1_i64 << 62,
    0
);
pcm_case!(
    u8_output_preserves_format_and_ring_behavior,
    U8,
    u8,
    64,
    192,
    128
);
pcm_case!(
    u16_output_preserves_format_and_ring_behavior,
    U16,
    u16,
    16_384,
    49_152,
    32_768
);
pcm_case!(
    u24_output_preserves_format_and_ring_behavior,
    U24,
    cpal::U24,
    cpal::U24::new(4_194_304).unwrap(),
    cpal::U24::new(12_582_912).unwrap(),
    cpal::U24::new(8_388_608).unwrap()
);
pcm_case!(
    u32_output_preserves_format_and_ring_behavior,
    U32,
    u32,
    1_u32 << 30,
    3_u32 << 30,
    1_u32 << 31
);
pcm_case!(
    u64_output_preserves_format_and_ring_behavior,
    U64,
    u64,
    1_u64 << 62,
    3_u64 << 62,
    1_u64 << 63
);
pcm_case!(
    f32_output_preserves_format_and_ring_behavior,
    F32,
    f32,
    -0.5,
    0.5,
    0.0
);
pcm_case!(
    f64_output_preserves_format_and_ring_behavior,
    F64,
    f64,
    -0.5,
    0.5,
    0.0
);

#[test]
fn output_dsd_is_rejected_before_a_pcm_builder_runs() {
    for format in [
        SampleFormat::DsdU8,
        SampleFormat::DsdU16,
        SampleFormat::DsdU32,
    ] {
        let calls = Cell::new(0);
        let error = dispatch(
            format,
            Probe {
                calls: &calls,
                fail: false,
            },
        )
        .unwrap_err();
        assert_eq!(calls.get(), 0);
        let AudioError::Device(message) = error else {
            panic!("unexpected unsupported-format error: {error:?}");
        };
        assert_eq!(message, format!("unsupported sample format {format:?}"));
    }
}

#[test]
fn output_builder_failure_keeps_its_variant_and_is_not_retried() {
    let calls = Cell::new(0);
    let error = dispatch(
        SampleFormat::F32,
        Probe {
            calls: &calls,
            fail: true,
        },
    )
    .unwrap_err();
    assert_eq!(calls.get(), 1);
    assert!(matches!(error, AudioError::NoDevice));
}
