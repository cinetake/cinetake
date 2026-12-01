//! Literal pixel oracles for the radial and line spectrum styles: bars on the
//! circle, a line through the band levels with its fill below, and nothing drawn
//! outside the annotation box, the circle or the stereo lanes.
use ct_draw::{Raster, normalized_spectrum, rasterize, rasterize_with_audio_signals};
use ct_model::annotation::{SpectrumBandCount, SpectrumInnerRadius, SpectrumStyle};
use ct_model::{Annotation, Time};

const COLOR: [u8; 4] = [240, 40, 80, 255];

fn spectrum(style: SpectrumStyle, size: [f32; 2], bands: SpectrumBandCount) -> Annotation {
    let mut annotation = Annotation::audio_spectrum();
    annotation.size = size;
    annotation.style.fill = Some(COLOR);
    annotation.spectrum_bands = bands;
    annotation.spectrum_style = style;
    annotation
}

fn render(annotation: &Annotation, signal: &[[f32; 32]; 2], scale: f32) -> Raster {
    rasterize_with_audio_signals(annotation, scale, Time::ZERO, None, None, Some(signal)).unwrap()
}

/// The raster pixel containing box point (x, y).
fn pixel(raster: &Raster, scale: f32, x: f32, y: f32) -> [u8; 4] {
    raster.pixel(
        ((x + raster.margin) * scale) as u32,
        ((y + raster.margin) * scale) as u32,
    )
}

fn radial(inner_radius: SpectrumInnerRadius) -> SpectrumStyle {
    SpectrumStyle::Radial { inner_radius }
}

/// A box point at `degrees` from the top of the circle towards `side` (-1 left).
fn polar(center: [f32; 2], side: f32, degrees: f32, radius: f32) -> (f32, f32) {
    let angle = degrees.to_radians();
    (
        center[0] + side * angle.sin() * radius,
        center[1] - angle.cos() * radius,
    )
}

/// Calls `f` with the box-space center of every raster pixel and its alpha.
fn each_pixel(raster: &Raster, scale: f32, mut f: impl FnMut(f32, f32, u8)) {
    for y in 0..raster.height {
        for x in 0..raster.width {
            let bx = (x as f32 + 0.5) / scale - raster.margin;
            let by = (y as f32 + 0.5) / scale - raster.margin;
            f(bx, by, raster.pixel(x, y)[3]);
        }
    }
}

/// Every raster pixel that lies completely outside the box stays transparent.
fn assert_inside_box(raster: &Raster, size: [f32; 2], scale: f32, context: &str) {
    let reach = 0.5 / scale;
    each_pixel(raster, scale, |x, y, alpha| {
        let outside =
            x + reach <= 0.0 || y + reach <= 0.0 || x - reach >= size[0] || y - reach >= size[1];
        if outside {
            assert_eq!(alpha, 0, "{context}: pixel at ({x}, {y}) outside the box");
        }
    });
}

#[test]
fn radial_bars_land_on_the_aspect_correct_circle_with_a_hollow_center() {
    // A wide box: the circle has radius 60 around (100, 60), not the box width.
    let size = [200.0, 120.0];
    let center = [100.0, 60.0];
    let mut signal = [[0.0; 32]; 2];
    // Eight display bands: slots of 22.5 degrees per half, bars of 18 degrees.
    signal[0][0] = 1.0; // left band 0, centered at 11.25 degrees
    signal[0][12] = 1.0; // left band 3, centered at 78.75 degrees
    signal[1][13] = 0.5; // right band 3 (group maximum), half reach
    for scale in [1.0, 2.0] {
        let raster = render(
            &spectrum(
                radial(SpectrumInnerRadius::Half),
                size,
                SpectrumBandCount::Eight,
            ),
            &signal,
            scale,
        );
        let at = |side, degrees, radius| {
            let (x, y) = polar(center, side, degrees, radius);
            pixel(&raster, scale, x, y)
        };
        // Full bars reach the circle and stop there.
        assert_eq!(at(-1.0, 11.25, 57.0), COLOR, "top-left bar near the rim");
        assert_eq!(at(-1.0, 78.75, 57.0), COLOR, "left bar near the rim");
        assert_eq!(at(-1.0, 78.75, 33.0), COLOR, "left bar at its inner end");
        assert_eq!(at(-1.0, 78.75, 64.0)[3], 0, "nothing beyond the circle");
        assert_eq!(pixel(&raster, scale, 20.0, 60.0)[3], 0, "box corner region");
        // The hollow center stays empty.
        assert_eq!(at(-1.0, 78.75, 25.0)[3], 0, "inside the inner radius");
        assert_eq!(pixel(&raster, scale, 100.0, 60.0)[3], 0, "center");
        // The right channel is mirrored and its half level reaches half the ring.
        assert_eq!(at(1.0, 78.75, 40.0), COLOR, "right half bar");
        assert_eq!(at(1.0, 78.75, 50.0)[3], 0, "right bar ends at its level");
        assert_eq!(at(-1.0, 78.75 + 22.5, 40.0)[3], 0, "unused left band");
        assert_eq!(at(1.0, 11.25, 57.0)[3], 0, "unused right band");
        // Gaps separate neighboring slots.
        assert_eq!(at(-1.0, 22.5, 50.0)[3], 0, "gap between slots");

        let outer = 60.0;
        let inner = 30.0;
        let reach = std::f32::consts::FRAC_1_SQRT_2 / scale;
        each_pixel(&raster, scale, |x, y, alpha| {
            let distance = ((x - center[0]).powi(2) + (y - center[1]).powi(2)).sqrt();
            if distance - reach > outer || distance + reach < inner {
                assert_eq!(alpha, 0, "pixel ({x}, {y}) outside the ring at {scale}");
            }
        });
        assert_inside_box(&raster, size, scale, "radial");
    }
}

#[test]
fn radial_inner_radius_and_band_count_change_only_the_ring_geometry() {
    let size = [120.0, 200.0]; // tall box: circle of radius 60 around (60, 100)
    let center = [60.0, 100.0];
    let mut signal = [[0.0; 32]; 2];
    signal[0][0] = 1.0;
    signal[1][0] = 1.0;
    let zero = render(
        &spectrum(
            radial(SpectrumInnerRadius::Zero),
            size,
            SpectrumBandCount::Eight,
        ),
        &signal,
        1.0,
    );
    let at = |raster: &Raster, side, degrees, radius| {
        let (x, y) = polar(center, side, degrees, radius);
        pixel(raster, 1.0, x, y)
    };
    // Without a hollow center the bars start at the middle of the circle.
    assert_eq!(at(&zero, -1.0, 11.25, 12.0), COLOR);
    assert_eq!(at(&zero, 1.0, 11.25, 12.0), COLOR);
    // Tall boxes keep a circle: the top bar stops 40 pixels below the box top.
    assert_eq!(at(&zero, -1.0, 11.25, 57.0), COLOR);
    assert_eq!(pixel(&zero, 1.0, 58.0, 20.0)[3], 0);
    let rings: Vec<_> = SpectrumInnerRadius::ALL
        .into_iter()
        .map(|inner| {
            render(
                &spectrum(radial(inner), size, SpectrumBandCount::Eight),
                &signal,
                1.0,
            )
        })
        .collect();
    for (index, inner) in SpectrumInnerRadius::ALL.into_iter().enumerate() {
        let hollow = 60.0 * inner.fraction();
        if hollow > 4.0 {
            assert_eq!(
                at(&rings[index], -1.0, 11.25, hollow - 3.0)[3],
                0,
                "{inner:?}"
            );
        }
        assert_eq!(
            at(&rings[index], -1.0, 11.25, hollow + 8.0),
            COLOR,
            "{inner:?}"
        );
    }
    for pair in rings.windows(2) {
        assert!(pair[0].rgba != pair[1].rgba);
    }
    // 32 bands make narrower bars: 11.25 degrees is a slot gap there.
    let narrow = render(
        &spectrum(
            radial(SpectrumInnerRadius::Zero),
            size,
            SpectrumBandCount::ThirtyTwo,
        ),
        &signal,
        1.0,
    );
    assert_eq!(at(&narrow, -1.0, 2.8125, 50.0), COLOR);
    assert_eq!(at(&narrow, -1.0, 11.25, 50.0)[3], 0);
}

/// Box y of a level on the left lane of a 100-pixel-high line spectrum at
/// scale >= 1: the 1.8-pixel line's center runs from 44.1 (silence) to 0.9.
fn left_line_y(level: f32) -> f32 {
    44.1 - 43.2 * level
}

/// Box x of display band `band` of eight in a 320-pixel-wide line spectrum.
fn line_x(band: usize) -> f32 {
    0.9 + 318.2 * (band as f32 + 0.5) / 8.0
}

fn line_signal() -> [[f32; 32]; 2] {
    let mut signal = [[0.0; 32]; 2];
    // Left display groups: 0.25, 0.25, 0.75, 0.5, 0.5, 0, 1, 0.
    for (group, level) in [0.25, 0.25, 0.75, 0.5, 0.5, 0.0, 1.0, 0.0]
        .into_iter()
        .enumerate()
    {
        signal[0][group * 4 + 1] = level;
    }
    signal[1][31] = 1.0;
    signal
}

#[test]
fn line_passes_through_every_band_level_without_overshoot() {
    let signal = line_signal();
    let size = [320.0, 100.0];
    for fill in [false, true] {
        let annotation = spectrum(SpectrumStyle::Line { fill }, size, SpectrumBandCount::Eight);
        for scale in [4.0, 2.5] {
            let raster = render(&annotation, &signal, scale);
            let at = |x, y| pixel(&raster, scale, x, y);
            for (band, level) in [0.25, 0.25, 0.75, 0.5, 0.5, 0.0, 1.0, 0.0]
                .into_iter()
                .enumerate()
            {
                assert_eq!(
                    at(line_x(band), left_line_y(level)),
                    COLOR,
                    "band {band} at {scale}"
                );
            }
            // Equal neighbors are joined by a straight plateau.
            assert_eq!(at((line_x(0) + line_x(1)) / 2.0, left_line_y(0.25)), COLOR);
            assert_eq!(at((line_x(3) + line_x(4)) / 2.0, left_line_y(0.5)), COLOR);
            // Flat ends reach the box sides inside the line width.
            assert_eq!(at(1.2, left_line_y(0.25)), COLOR);
            assert_eq!(at(318.5, left_line_y(0.0)), COLOR);
            // Nothing above the line: not above a peak, nor a plateau.
            assert_eq!(at(line_x(2), left_line_y(0.75) - 3.0)[3], 0);
            assert_eq!(at((line_x(3) + line_x(4)) / 2.0, 19.0)[3], 0);
            // A monotone curve: from the 0.25 plateau to the 0.75 peak it never
            // rises above the peak, from the peak down never dips below 0.5.
            each_pixel(&raster, scale, |x, y, alpha| {
                // Pixels completely beyond the line's half width (0.9).
                let reach = 0.5 / scale + 0.95;
                if x > line_x(0) && x < line_x(3) && y + reach < left_line_y(0.75) {
                    assert_eq!(alpha, 0, "overshoot at ({x}, {y})");
                }
                let below = y - reach > left_line_y(0.5) && y < 45.0;
                if x > line_x(2) && x < line_x(4) && below && !fill {
                    assert_eq!(alpha, 0, "undershoot at ({x}, {y})");
                }
            });
            // The right lane draws its own channel: high band only.
            assert_eq!(at(line_x(7), 55.9), COLOR, "right peak at the lane top");
            assert_eq!(at(line_x(0), 99.1), COLOR, "right silence on the baseline");
            assert_eq!(at(line_x(0), 90.0)[3], 0, "above the right baseline");
            assert_inside_box(&raster, size, scale, "line");
        }
    }
}

#[test]
fn line_fill_covers_exactly_the_area_below_the_line_in_each_lane() {
    let signal = line_signal();
    let size = [320.0, 100.0];
    let scale = 4.0;
    let filled = render(
        &spectrum(SpectrumStyle::LINE, size, SpectrumBandCount::Eight),
        &signal,
        scale,
    );
    let open = render(
        &spectrum(
            SpectrumStyle::Line { fill: false },
            size,
            SpectrumBandCount::Eight,
        ),
        &signal,
        scale,
    );
    // 40 % of the line color's opacity, premultiplied.
    let area = [96, 16, 32, 102];
    for (x, y) in [
        (line_x(2), 30.0),
        (line_x(2), 44.5),
        (line_x(6), 20.0),
        (line_x(0), 40.0),
        ((line_x(3) + line_x(4)) / 2.0, 30.0),
        (line_x(7), 80.0),
    ] {
        assert_eq!(pixel(&filled, scale, x, y), area, "filled below ({x}, {y})");
        assert_eq!(pixel(&open, scale, x, y)[3], 0, "open below ({x}, {y})");
    }
    for (x, y) in [
        (line_x(2), 8.0),
        (line_x(5), 30.0),
        (line_x(0), 96.0),
        (line_x(0), 50.0),
        (line_x(7), 50.0),
        (line_x(3), 2.0),
    ] {
        let alpha = pixel(&filled, scale, x, y)[3];
        assert!(
            alpha == 0 || pixel(&filled, scale, x, y) == COLOR,
            "no fill above the line or in the lane gap ({x}, {y}): {alpha}"
        );
    }
    // The lane gap stays empty in both variants.
    for raster in [&filled, &open] {
        each_pixel(raster, scale, |x, y, alpha| {
            if y > 45.0 + 0.5 / scale && y < 55.0 - 0.5 / scale && x > 0.0 && x < 320.0 {
                assert_eq!(alpha, 0, "lane gap at ({x}, {y})");
            }
        });
    }
    // A translucent color keeps its own opacity on the line and 40 % below it.
    let mut translucent = spectrum(SpectrumStyle::LINE, size, SpectrumBandCount::Eight);
    translucent.style.fill = Some([200, 100, 50, 128]);
    let raster = render(&translucent, &signal, scale);
    let mut open_translucent = translucent.clone();
    open_translucent.spectrum_style = SpectrumStyle::Line { fill: false };
    let open_translucent = render(&open_translucent, &signal, scale);
    assert_eq!(pixel(&raster, scale, line_x(6), 0.4)[3], 128, "line");
    assert_eq!(pixel(&raster, scale, line_x(6), 20.0)[3], 51, "area");
    // The area never shows through the line: the lower half of the 1.8-pixel line
    // (which lies over the area) has the same color as its upper half and as the
    // open line, at a peak, on a plateau and on the silence baseline.
    for (x, center) in [
        (line_x(6), left_line_y(1.0)),
        ((line_x(3) + line_x(4)) / 2.0, left_line_y(0.5)),
        (line_x(5), left_line_y(0.0)),
        (line_x(0), 99.1),
    ] {
        let upper = pixel(&raster, scale, x, center - 0.5);
        let lower = pixel(&raster, scale, x, center + 0.5);
        assert_eq!(upper[3], 128, "upper half at ({x}, {center})");
        assert_eq!(lower, upper, "lower half at ({x}, {center})");
        assert_eq!(
            lower,
            pixel(&open_translucent, scale, x, center + 0.5),
            "filled and open line at ({x}, {center})"
        );
    }
}

#[test]
fn every_style_stays_inside_its_box_at_full_level_and_any_scale() {
    let full = [[1.0; 32]; 2];
    let mut alternating = [[0.0; 32]; 2];
    for band in (0..32).step_by(2) {
        alternating[0][band] = 1.0;
        alternating[1][band + 1] = 1.0;
    }
    let styles = [
        SpectrumStyle::Bars,
        radial(SpectrumInnerRadius::Zero),
        radial(SpectrumInnerRadius::ThreeQuarters),
        SpectrumStyle::Line { fill: false },
        SpectrumStyle::LINE,
    ];
    for style in styles {
        for size in [[320.0, 100.0], [37.0, 91.0], [91.0, 37.0], [9.0, 5.0]] {
            for bands in SpectrumBandCount::ALL {
                for scale in [0.5, 1.0, 1.75, 3.0] {
                    for signal in [&full, &alternating] {
                        let raster = render(&spectrum(style, size, bands), signal, scale);
                        assert_inside_box(
                            &raster,
                            size,
                            scale,
                            &format!("{style:?} {size:?} {bands:?} {scale}"),
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn silence_warmup_and_raw_input_follow_the_shared_pipeline() {
    let size = [320.0, 100.0];
    let silence = [[0.0; 32]; 2];
    let mut raw = line_signal();
    raw[0][0] = f32::NAN;
    raw[0][2] = f32::INFINITY;
    raw[1][3] = -1.0;
    raw[1][5] = 3.0;
    for style in [radial(SpectrumInnerRadius::Half), SpectrumStyle::LINE] {
        let annotation = spectrum(style, size, SpectrumBandCount::Eight);
        // Missing (warm-up) input draws nothing at all, as for bars.
        assert!(rasterize(&annotation, 1.0).is_none());
        assert!(
            rasterize_with_audio_signals(&annotation, 1.0, Time::ZERO, Some([1.0; 2]), None, None)
                .is_none()
        );
        // Raw and normalized input give identical pixels.
        assert!(
            render(&annotation, &raw, 2.0).rgba
                == render(&annotation, &normalized_spectrum(&raw), 2.0).rgba,
            "{style:?}"
        );
        // A transparent or missing color draws nothing.
        for fill in [None, Some([1, 2, 3, 0])] {
            let mut blank = annotation.clone();
            blank.style.fill = fill;
            assert!(render(&blank, &raw, 1.0).rgba.iter().all(|&b| b == 0));
        }
    }
    // Measured silence: radial bars have no length, the line rests on the baseline.
    let radial_silence = render(
        &spectrum(
            radial(SpectrumInnerRadius::Half),
            size,
            SpectrumBandCount::Eight,
        ),
        &silence,
        1.0,
    );
    assert!(radial_silence.rgba.iter().all(|&b| b == 0));
    let line_silence = render(
        &spectrum(SpectrumStyle::LINE, size, SpectrumBandCount::Eight),
        &silence,
        4.0,
    );
    for x in [2.0, 100.0, 318.0] {
        assert_eq!(pixel(&line_silence, 4.0, x, 44.1), COLOR);
        assert_eq!(pixel(&line_silence, 4.0, x, 99.1), COLOR);
        assert_eq!(pixel(&line_silence, 4.0, x, 42.0)[3], 0);
    }
}

#[test]
fn styles_share_the_band_reduction_and_differ_only_in_geometry() {
    let size = [240.0, 240.0];
    let signal = line_signal();
    let images: Vec<_> = [
        SpectrumStyle::Bars,
        radial(SpectrumInnerRadius::Half),
        SpectrumStyle::Line { fill: false },
        SpectrumStyle::LINE,
    ]
    .into_iter()
    .map(|style| {
        render(
            &spectrum(style, size, SpectrumBandCount::Eight),
            &signal,
            1.0,
        )
    })
    .collect();
    for (index, image) in images.iter().enumerate() {
        assert_eq!(
            (image.width, image.height, image.margin),
            (images[0].width, images[0].height, images[0].margin)
        );
        for other in &images[index + 1..] {
            assert!(image.rgba != other.rgba);
        }
    }
    // Grouping keeps each group's maximum for every style: moving a level within
    // its group of four leaves the pixels unchanged.
    let mut moved = signal;
    moved[0][1] = 0.0;
    moved[0][3] = 0.25;
    for style in [radial(SpectrumInnerRadius::Half), SpectrumStyle::LINE] {
        let annotation = spectrum(style, size, SpectrumBandCount::Eight);
        assert!(render(&annotation, &signal, 1.0).rgba == render(&annotation, &moved, 1.0).rgba);
        let wide = spectrum(style, size, SpectrumBandCount::ThirtyTwo);
        assert!(render(&wide, &signal, 1.0).rgba != render(&wide, &moved, 1.0).rgba);
    }
}
