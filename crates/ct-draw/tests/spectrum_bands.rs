//! Literal pixel oracles distinguish grouped columns from the old 32 columns.
use ct_draw::{Raster, rasterize_with_audio_signals};
use ct_model::annotation::SpectrumBandCount;
use ct_model::{Annotation, Time};

const COLOR: [u8; 4] = [240, 40, 80, 255];

fn render(bands: SpectrumBandCount, signal: &[[f32; 32]; 2], scale: f32) -> Raster {
    let mut annotation = Annotation::audio_spectrum();
    annotation.size = [320.0, 100.0];
    annotation.style.fill = Some(COLOR);
    annotation.spectrum_bands = bands;
    rasterize_with_audio_signals(&annotation, scale, Time::ZERO, None, None, Some(signal)).unwrap()
}

fn pixel(raster: &Raster, scale: f32, x: f32, y: f32) -> [u8; 4] {
    raster.pixel(
        ((x + raster.margin) * scale) as u32,
        ((y + raster.margin) * scale) as u32,
    )
}

#[test]
fn eight_columns_preserve_maximum_height_frequency_edges_and_channel_separation() {
    let mut signal = [[0.0; 32]; 2];
    signal[0][3] = 1.0;
    signal[0][4] = 0.5;
    signal[1][31] = 0.25;
    for scale in [1.0, 2.0] {
        let raster = render(SpectrumBandCount::Eight, &signal, scale);
        for (x, y) in [(8.0, 8.0), (32.0, 8.0), (60.0, 30.0), (300.0, 94.0)] {
            assert_eq!(pixel(&raster, scale, x, y), COLOR, "filled {x},{y}");
        }
        for (x, y) in [
            (40.0, 30.0),
            (60.0, 20.0),
            (300.0, 85.0),
            (20.0, 75.0),
            (20.0, 50.0),
        ] {
            assert_eq!(pixel(&raster, scale, x, y)[3], 0, "empty {x},{y}");
        }
    }
}

#[test]
fn sixteen_columns_include_both_members_and_keep_adjacent_groups_separate() {
    let mut signal = [[0.0; 32]; 2];
    signal[0][1] = 0.75;
    signal[0][2] = 0.25;
    signal[1][30] = 1.0;
    let raster = render(SpectrumBandCount::Sixteen, &signal, 1.0);
    for (x, y) in [(5.0, 20.0), (15.0, 20.0), (30.0, 40.0), (315.0, 60.0)] {
        assert_eq!(pixel(&raster, 1.0, x, y), COLOR);
    }
    for (x, y) in [(20.0, 20.0), (30.0, 30.0), (310.0, 10.0)] {
        assert_eq!(pixel(&raster, 1.0, x, y)[3], 0);
    }
}

#[test]
fn grouped_nonfinite_input_is_normalized_before_reduction_and_silence_stays_empty() {
    let mut raw = [[0.0; 32]; 2];
    raw[0][0] = f32::NAN;
    raw[0][1] = f32::INFINITY;
    raw[0][2] = -1.0;
    raw[0][3] = 2.0;
    let mut clean = [[0.0; 32]; 2];
    clean[0][3] = 1.0;
    for bands in SpectrumBandCount::ALL {
        assert_eq!(
            render(bands, &raw, 1.0).rgba,
            render(bands, &clean, 1.0).rgba
        );
        assert!(
            render(bands, &[[0.0; 32]; 2], 1.0)
                .rgba
                .iter()
                .all(|byte| *byte == 0)
        );
    }
}
