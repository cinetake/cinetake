use super::fixture::{native_mono, samples};

#[test]
fn native_twenty_four_bit_bounds_follow_mono_mixing() {
    for (input, volume) in [
        ([1.5, -0.5, -1.5, 0.5], 1.0),
        ([0.75, -0.25, -0.75, 0.25], 2.0),
    ] {
        let signed: Vec<_> = native_mono::<cpal::I24>(&input, volume)
            .iter()
            .map(|sample| sample.inner())
            .collect();
        let unsigned: Vec<_> = native_mono::<cpal::U24>(&input, volume)
            .iter()
            .map(|sample| sample.inner())
            .collect();
        assert_eq!(signed, [4_194_304, -4_194_304]);
        assert_eq!(unsigned, [12_582_912, 4_194_304]);
    }
}

fn endpoint_input() -> [f32; 8] {
    [
        -1.0,
        1.0,
        -1.25,
        1.25,
        f32::from_bits(1.0_f32.to_bits() - 1),
        0.0,
        -0.5,
        0.5,
    ]
}

#[test]
fn native_i24_endpoints_and_volume_never_leave_the_pcm_range() {
    let out = samples::<cpal::I24>(&endpoint_input(), 1.0, true);
    let actual: Vec<_> = out.iter().map(|sample| sample.inner()).collect();
    assert_eq!(
        actual,
        [
            -8_388_608, 8_388_607, -8_388_608, 8_388_607, 8_388_607, 0, -4_194_304, 4_194_304
        ]
    );
    assert!(
        out.iter()
            .all(|sample| cpal::I24::new(sample.inner()).is_some())
    );
    let gained = samples::<cpal::I24>(&[-0.5, 0.5], 2.0, true);
    assert_eq!(gained[0].inner(), -8_388_608);
    assert_eq!(gained[1].inner(), 8_388_607);
}

#[test]
fn native_u24_endpoints_and_volume_never_leave_the_pcm_range() {
    let out = samples::<cpal::U24>(&endpoint_input(), 1.0, true);
    let actual: Vec<_> = out.iter().map(|sample| sample.inner()).collect();
    assert_eq!(
        actual,
        [
            0, 16_777_215, 0, 16_777_215, 16_777_215, 8_388_608, 4_194_304, 12_582_912
        ]
    );
    assert!(
        out.iter()
            .all(|sample| cpal::U24::new(sample.inner()).is_some())
    );
    let gained = samples::<cpal::U24>(&[-0.5, 0.5], 2.0, true);
    assert_eq!(gained[0].inner(), 0);
    assert_eq!(gained[1].inner(), 16_777_215);
}

#[test]
fn float_output_and_public_render_keep_full_scale_and_gain_headroom() {
    let input = [-1.0, 1.0, -1.25, 1.25];
    let expected = [-2.0, 2.0, -2.5, 2.5];
    for native in [false, true] {
        assert_eq!(samples::<f32>(&input, 2.0, native), expected);
        assert_eq!(samples::<f64>(&input, 2.0, native), expected.map(f64::from));
    }
}

#[test]
fn ordinary_integer_outputs_keep_their_existing_endpoint_saturation() {
    let input = [-1.0, 1.0, -1.25, 1.25];
    macro_rules! endpoints {
        ($sample:ty) => {
            assert_eq!(
                samples::<$sample>(&input, 1.0, true),
                [
                    <$sample>::MIN,
                    <$sample>::MAX,
                    <$sample>::MIN,
                    <$sample>::MAX
                ]
            );
        };
    }
    endpoints!(i8);
    endpoints!(i16);
    endpoints!(i32);
    endpoints!(i64);
    endpoints!(u8);
    endpoints!(u16);
    endpoints!(u32);
    endpoints!(u64);
}
