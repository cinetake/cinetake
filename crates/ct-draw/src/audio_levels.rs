//! Two stereo peak bars on a fixed -60..0 dBFS scale.

use ct_model::annotation::{Annotation, ShapeKind};
use tiny_skia::{Pixmap, Transform};

/// Finite normalized heights, shared by drawing and runtime image cache identity.
/// Non-positive/non-finite input is silence; positive overflow clips at full scale.
pub fn heights(peaks: [f32; 2]) -> [f32; 2] {
    peaks.map(|peak| {
        if !peak.is_finite() || peak <= 0.001 {
            0.0
        } else if peak >= 1.0 {
            1.0
        } else {
            ((20.0 * peak.log10() + 60.0) / 60.0).clamp(0.0, 1.0)
        }
    })
}

pub(crate) fn draw(
    pixmap: &mut Pixmap,
    annotation: &Annotation,
    heights: [f32; 2],
    transform: Transform,
) {
    let [width, height] = annotation.size;
    let gap = width * 0.1;
    let bar_width = (width - gap) * 0.5;
    for (channel, fraction) in heights.into_iter().enumerate() {
        if fraction == 0.0 {
            continue;
        }
        let bar_height = height * fraction;
        let bar = Annotation {
            size: [bar_width, bar_height],
            ..annotation.clone()
        };
        let positioned =
            transform.pre_translate(channel as f32 * (bar_width + gap), height - bar_height);
        crate::shape::draw_shape(pixmap, ShapeKind::Rectangle, &bar, positioned);
    }
}
