//! Two frequency-ordered stereo lanes using already normalized visual heights.

use ct_model::Annotation;
use ct_model::annotation::SpectrumStyle;
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Rect, Transform};

/// Left channel above right; low to high frequency in each 32-band lane.
pub type SpectrumDisplay = [[f32; 32]; 2];

/// Finite display heights shared by raster geometry and exact image-cache keys.
/// Non-finite/non-positive values become canonical +0; values above one clip.
/// No decibel conversion is performed on this already normalized signal.
pub fn normalized_spectrum(signal: &SpectrumDisplay) -> SpectrumDisplay {
    signal.map(|channel| {
        channel.map(|height| {
            if !height.is_finite() || height <= 0.0 {
                0.0
            } else {
                height.min(1.0)
            }
        })
    })
}

/// Display levels of one channel: the strongest normalized level of each
/// contiguous group of `band_count` groups, low to high frequency. Default groups
/// contain one band. Every style reduces the shared 32 bands the same way.
pub(crate) fn grouped(bands: &[f32; 32], band_count: usize) -> impl Iterator<Item = f32> + '_ {
    bands
        .chunks_exact(32 / band_count)
        .map(|group| group.iter().copied().fold(0.0_f32, f32::max))
}

pub(crate) fn draw(
    pixmap: &mut Pixmap,
    annotation: &Annotation,
    signal: &SpectrumDisplay,
    transform: Transform,
    scale: f32,
) {
    let Some(color) = annotation.style.fill.filter(|color| color[3] > 0) else {
        return;
    };
    match annotation.spectrum_style {
        SpectrumStyle::Bars => draw_bars(pixmap, annotation, signal, transform, color),
        SpectrumStyle::Radial { inner_radius } => crate::audio_spectrum_styles::draw_radial(
            pixmap,
            annotation,
            signal,
            transform,
            color,
            inner_radius.fraction(),
        ),
        SpectrumStyle::Line { fill } => crate::audio_spectrum_styles::draw_line(
            pixmap, annotation, signal, transform, color, fill, scale,
        ),
    }
}

fn draw_bars(
    pixmap: &mut Pixmap,
    annotation: &Annotation,
    signal: &SpectrumDisplay,
    transform: Transform,
    color: [u8; 4],
) {
    let [width, height] = annotation.size;
    let lane_height = height * 0.45;
    let lane_gap = height * 0.1;
    let band_count = annotation.spectrum_bands.count();
    let column = width / band_count as f32;
    let bar_gap = column * 0.2;
    let bar_width = column - bar_gap;
    let mut path = PathBuilder::new();
    for (channel, bands) in signal.iter().enumerate() {
        let bottom = channel as f32 * (lane_height + lane_gap) + lane_height;
        for (band, fraction) in grouped(bands, band_count).enumerate() {
            if fraction == 0.0 {
                continue;
            }
            let bar_height = lane_height * fraction;
            let left = band as f32 * column + bar_gap * 0.5;
            if let Some(rect) = Rect::from_xywh(left, bottom - bar_height, bar_width, bar_height) {
                path.push_rect(rect);
            }
        }
    }
    if let Some(path) = path.finish() {
        let mut paint = Paint::default();
        paint.set_color_rgba8(color[0], color[1], color[2], color[3]);
        paint.anti_alias = true;
        pixmap.fill_path(&path, &paint, FillRule::Winding, transform, None);
    }
}
