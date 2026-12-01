//! Signed stereo min/max envelopes on a fixed linear amplitude scale.

use ct_model::Annotation;
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Rect, Transform};

pub const WAVEFORM_BUCKETS: usize = 100;

/// Signed ranges for one complete bucket, before display normalization.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct WaveformBucket {
    pub min: [f32; 2],
    pub max: [f32; 2],
}

/// Oldest to newest bucket of the enclosing composition's trailing second.
pub type WaveformWindow = [WaveformBucket; WAVEFORM_BUCKETS];

/// Finite, clipped and ordered ranges shared by raster and cache identity.
/// Non-finite endpoints become zero; signed zero has one canonical representation.
pub fn normalized_waveform(window: &WaveformWindow) -> WaveformWindow {
    window.map(|bucket| {
        let mut result = WaveformBucket::default();
        for channel in 0..2 {
            let a = endpoint(bucket.min[channel]);
            let b = endpoint(bucket.max[channel]);
            result.min[channel] = a.min(b);
            result.max[channel] = a.max(b);
        }
        result
    })
}

fn endpoint(value: f32) -> f32 {
    if !value.is_finite() || value == 0.0 {
        0.0
    } else {
        value.clamp(-1.0, 1.0)
    }
}

pub(crate) fn draw(
    pixmap: &mut Pixmap,
    annotation: &Annotation,
    window: &WaveformWindow,
    transform: Transform,
    scale: f32,
) {
    let Some(color) = annotation.style.fill.filter(|color| color[3] > 0) else {
        return;
    };
    let [width, height] = annotation.size;
    let lane = height * 0.45;
    let gap = height * 0.1;
    // Selecting a shorter display only crops already completed buckets. The
    // right edge still ends at the same composition-relative clock.
    let columns = WAVEFORM_BUCKETS * usize::from(annotation.waveform_window_ms.millis()) / 1000;
    let window = &window[WAVEFORM_BUCKETS - columns..];
    let column = width / columns as f32;
    let trace = (1.0 / scale).min(lane);
    let mut path = PathBuilder::new();
    for (index, bucket) in window.iter().enumerate() {
        for channel in 0..2 {
            let origin = channel as f32 * (lane + gap);
            let upper = origin + (1.0 - bucket.max[channel]) * lane * 0.5;
            let lower = origin + (1.0 - bucket.min[channel]) * lane * 0.5;
            let thickness = (lower - upper).max(trace).min(lane);
            let top = (upper + (lower - upper) * 0.5 - thickness * 0.5)
                .clamp(origin, (origin + lane - thickness).max(origin));
            if let Some(rect) = Rect::from_xywh(index as f32 * column, top, column, thickness) {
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
