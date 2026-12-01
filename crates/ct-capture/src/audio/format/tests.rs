use std::cell::Cell;

use super::*;
use crate::audio::to_stereo;

#[derive(Debug)]
struct Selected {
    format: SampleFormat,
    stereo_silence: Vec<f32>,
}

struct Probe<'a> {
    calls: &'a Cell<usize>,
    fail: bool,
}

impl InputBuilder for Probe<'_> {
    type Stream = Selected;

    fn build<T>(self) -> Result<Self::Stream, AudioCaptureError>
    where
        T: SizedSample,
        f32: FromSample<T>,
    {
        self.calls.set(self.calls.get() + 1);
        if self.fail {
            return Err(AudioCaptureError::NotFound("builder sentinel".into()));
        }
        Ok(Selected {
            format: T::FORMAT,
            stereo_silence: to_stereo(&[T::EQUILIBRIUM], 1),
        })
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
    .unwrap_or_else(|error| panic!("supported PCM {format:?} was rejected: {error}"));
    assert_eq!(calls.get(), 1, "build the selected format exactly once");
    assert_eq!(selected.format, format, "CPAL uses this exact T::FORMAT");
    assert_eq!(selected.stereo_silence, [0.0, 0.0]);
}

macro_rules! pcm_case {
    ($name:ident, $format:ident) => {
        #[test]
        fn $name() {
            selects(SampleFormat::$format);
        }
    };
}

pcm_case!(dispatch_i8_uses_the_exact_pcm_type, I8);
pcm_case!(dispatch_i16_uses_the_exact_pcm_type, I16);
pcm_case!(dispatch_i24_uses_the_exact_pcm_type, I24);
pcm_case!(dispatch_i32_uses_the_exact_pcm_type, I32);
pcm_case!(dispatch_i64_uses_the_exact_pcm_type, I64);
pcm_case!(dispatch_u8_uses_the_exact_pcm_type, U8);
pcm_case!(dispatch_u16_uses_the_exact_pcm_type, U16);
pcm_case!(dispatch_u24_uses_the_exact_pcm_type, U24);
pcm_case!(dispatch_u32_uses_the_exact_pcm_type, U32);
pcm_case!(dispatch_u64_uses_the_exact_pcm_type, U64);
pcm_case!(dispatch_f32_uses_the_exact_pcm_type, F32);
pcm_case!(dispatch_f64_uses_the_exact_pcm_type, F64);

#[test]
fn dsd_words_are_rejected_without_building_a_pcm_stream() {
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
        assert_eq!(calls.get(), 0, "DSD needs a separate bitstream decoder");
        let AudioCaptureError::Device(message) = error else {
            panic!("unexpected unsupported-format error: {error:?}");
        };
        assert_eq!(message, format!("unsupported sample format {format:?}"));
    }
}

#[test]
fn a_selected_builder_error_is_propagated_without_retry_or_replacement() {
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
    assert!(
        matches!(error, AudioCaptureError::NotFound(ref message) if message == "builder sentinel")
    );
}

#[test]
fn unsigned_eight_bit_pcm_uses_its_midpoint_and_full_scale() {
    assert_eq!(
        to_stereo(&[0_u8, 64, 128, 192, 255], 1),
        [
            -1.0,
            -1.0,
            -0.5,
            -0.5,
            0.0,
            0.0,
            0.5,
            0.5,
            127.0 / 128.0,
            127.0 / 128.0,
        ]
    );
}

#[test]
fn signed_twenty_four_bit_pcm_uses_its_own_range_and_stereo_order() {
    let samples = [-4_194_304, 4_194_304, 0, 0].map(|value| cpal::I24::new(value).unwrap());
    assert_eq!(to_stereo(&samples, 2), [-0.5, 0.5, 0.0, 0.0]);
}

#[test]
fn signed_sixty_four_bit_pcm_preserves_half_scale() {
    let samples = [-(1_i64 << 62), 0, 1_i64 << 62];
    assert_eq!(to_stereo(&samples, 1), [-0.5, -0.5, 0.0, 0.0, 0.5, 0.5]);
}

#[test]
fn double_precision_pcm_keeps_signed_half_scale() {
    assert_eq!(
        to_stereo(&[-1.0_f64, -0.5, 0.0, 0.5, 1.0], 1),
        [-1.0, -1.0, -0.5, -0.5, 0.0, 0.0, 0.5, 0.5, 1.0, 1.0]
    );
}

#[test]
fn unsigned_twenty_four_bit_pcm_uses_its_own_midpoint() {
    let samples = [4_194_304, 8_388_608, 12_582_912].map(|value| cpal::U24::new(value).unwrap());
    assert_eq!(to_stereo(&samples, 1), [-0.5, -0.5, 0.0, 0.0, 0.5, 0.5]);
}
