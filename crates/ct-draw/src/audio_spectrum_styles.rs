//! Radial and line drawings of the shared stereo spectrum. Both read the same
//! normalized display heights and display band groups as the bar style, and both
//! keep every drawn pixel (antialiasing included) inside the annotation box.

use ct_model::Annotation;
use tiny_skia::{
    BlendMode, Color, FillRule, LineCap, LineJoin, Mask, Paint, PathBuilder, Pixmap, PixmapPaint,
    Rect, Stroke, Transform,
};

use crate::audio_spectrum::{SpectrumDisplay, grouped};

/// Share of each angular slot a radial bar covers; the rest is the gap.
const RADIAL_BAR: f32 = 0.8;
/// Opacity of the area below a line, relative to the line color.
const LINE_FILL_OPACITY: f32 = 0.4;

fn paint(color: [u8; 4]) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color_rgba8(color[0], color[1], color[2], color[3]);
    paint.anti_alias = true;
    paint
}

/// Bars around the largest circle centered in the box (a circle in any box aspect).
/// The left channel takes the left half and the right channel the mirrored right
/// half; each half runs from low frequencies at the top to high ones at the bottom.
/// A bar starts at `inner_fraction` of the radius and reaches out by its level.
pub(crate) fn draw_radial(
    pixmap: &mut Pixmap,
    annotation: &Annotation,
    signal: &SpectrumDisplay,
    transform: Transform,
    color: [u8; 4],
    inner_fraction: f32,
) {
    let [width, height] = annotation.size;
    let center = [width * 0.5, height * 0.5];
    let outer = width.min(height) * 0.5;
    let inner = outer * inner_fraction.clamp(0.0, 1.0);
    let band_count = annotation.spectrum_bands.count();
    let slot = std::f32::consts::PI / band_count as f32;
    let half_bar = slot * RADIAL_BAR * 0.5;
    let mut path = PathBuilder::new();
    for (channel, bands) in signal.iter().enumerate() {
        let arc = Arc {
            center,
            // Left channel counterclockwise from the top, right channel clockwise.
            side: if channel == 0 { -1.0 } else { 1.0 },
        };
        for (band, level) in grouped(bands, band_count).enumerate() {
            if level == 0.0 {
                continue;
            }
            let middle = (band as f32 + 0.5) * slot;
            let (from, to) = (middle - half_bar, middle + half_bar);
            let reach = inner + (outer - inner) * level;
            let [x, y] = arc.point(from, inner);
            path.move_to(x, y);
            let [x, y] = arc.point(from, reach);
            path.line_to(x, y);
            arc.curve(&mut path, reach, from, to);
            let [x, y] = arc.point(to, inner);
            path.line_to(x, y);
            if inner > 0.0 {
                arc.curve(&mut path, inner, to, from);
            }
            path.close();
        }
    }
    if let Some(path) = path.finish() {
        pixmap.fill_path(&path, &paint(color), FillRule::Winding, transform, None);
    }
}

/// Angles are measured from the top of the circle towards `side` (-1 left, 1 right).
struct Arc {
    center: [f32; 2],
    side: f32,
}

impl Arc {
    fn point(&self, angle: f32, radius: f32) -> [f32; 2] {
        [
            self.center[0] + self.side * angle.sin() * radius,
            self.center[1] - angle.cos() * radius,
        ]
    }

    /// Appends the arc of `radius` from angle `from` to `to` (at most a quarter
    /// turn) as one cubic segment; the current point must be its start.
    fn curve(&self, path: &mut PathBuilder, radius: f32, from: f32, to: f32) {
        let k = 4.0 / 3.0 * ((to - from) / 4.0).tan() * radius;
        let tangent = |angle: f32| [self.side * angle.cos(), angle.sin()];
        let [x0, y0] = self.point(from, radius);
        let [x1, y1] = self.point(to, radius);
        let [tx0, ty0] = tangent(from);
        let [tx1, ty1] = tangent(to);
        path.cubic_to(
            x0 + k * tx0,
            y0 + k * ty0,
            x1 - k * tx1,
            y1 - k * ty1,
            x1,
            y1,
        );
    }
}

/// A smooth line through the band levels of each stereo lane (left above right,
/// the same lanes as the bars), optionally with the area below it filled in the
/// line color at reduced opacity. The curve never overshoots the levels between
/// two bands, and the whole stroke stays inside its lane: its center keeps half the
/// line width from the lane edges, and a lane mask also catches the stroker's
/// curve approximation at small raster scales.
///
/// A filled lane is composed in its own layer: the area first, then the line
/// replaces the area under it (antialiased edges blend between the two), and the
/// layer is laid over the result. So a translucent line keeps one opacity over its
/// whole width instead of a darker lower half where it covers the area.
pub(crate) fn draw_line(
    pixmap: &mut Pixmap,
    annotation: &Annotation,
    signal: &SpectrumDisplay,
    transform: Transform,
    color: [u8; 4],
    fill: bool,
    scale: f32,
) {
    let [width, height] = annotation.size;
    let lane_height = height * 0.45;
    let lane_gap = height * 0.1;
    // At least one raster pixel wide, but never wider than half the lane or box.
    let line_width = (lane_height * 0.04)
        .max(1.0 / scale)
        .min(lane_height * 0.5)
        .min(width * 0.5);
    if !line_width.is_finite() || line_width <= 0.0 {
        return;
    }
    let half = line_width * 0.5;
    let band_count = annotation.spectrum_bands.count();
    let stroke = Stroke {
        width: line_width,
        line_cap: LineCap::Butt,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    let fill_paint = paint([
        color[0],
        color[1],
        color[2],
        (f32::from(color[3]) * LINE_FILL_OPACITY).round() as u8,
    ]);
    let line_paint = paint(color);
    let mut layer_line_paint = paint(color);
    layer_line_paint.blend_mode = BlendMode::Source;
    let Some(mut lane_mask) = Mask::new(pixmap.width(), pixmap.height()) else {
        return;
    };
    let mut layer = None;
    if fill {
        let Some(pixmap) = Pixmap::new(pixmap.width(), pixmap.height()) else {
            return;
        };
        layer = Some(pixmap);
    }
    for (channel, bands) in signal.iter().enumerate() {
        let bottom = channel as f32 * (lane_height + lane_gap) + lane_height;
        let Some(lane) = Rect::from_xywh(0.0, bottom - lane_height, width, lane_height) else {
            return;
        };
        lane_mask.clear();
        lane_mask.fill_path(
            &PathBuilder::from_rect(lane),
            FillRule::Winding,
            true,
            transform,
        );
        // The line's center runs inside the lane shrunk by half the line width.
        let level_y = |level: f32| bottom - half - (lane_height - line_width) * level;
        let levels: Vec<f32> = grouped(bands, band_count).collect();
        let mut points = Vec::with_capacity(band_count + 2);
        points.push([half, level_y(levels[0])]);
        for (band, &level) in levels.iter().enumerate() {
            let x = half + (width - line_width) * (band as f32 + 0.5) / band_count as f32;
            points.push([x, level_y(level)]);
        }
        points.push([width - half, level_y(levels[band_count - 1])]);
        let tangents = monotone_tangents(&points);
        let mut line = PathBuilder::new();
        line.move_to(points[0][0], points[0][1]);
        curve(&mut line, &points, &tangents);
        let line = line.finish();
        let Some(layer) = layer.as_mut() else {
            if let Some(line) = &line {
                pixmap.stroke_path(line, &line_paint, &stroke, transform, Some(&lane_mask));
            }
            continue;
        };
        // Only this lane is in the layer, so the replacing line cannot reach the
        // other lane's pixels where their antialiased edges share a raster row.
        layer.fill(Color::TRANSPARENT);
        let mut area = PathBuilder::new();
        area.move_to(points[0][0], bottom);
        area.line_to(points[0][0], points[0][1]);
        curve(&mut area, &points, &tangents);
        area.line_to(points[points.len() - 1][0], bottom);
        area.close();
        if let Some(area) = area.finish() {
            layer.fill_path(
                &area,
                &fill_paint,
                FillRule::Winding,
                transform,
                Some(&lane_mask),
            );
        }
        if let Some(line) = &line {
            layer.stroke_path(
                line,
                &layer_line_paint,
                &stroke,
                transform,
                Some(&lane_mask),
            );
        }
        pixmap.draw_pixmap(
            0,
            0,
            layer.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
}

/// Slopes of a monotone piecewise cubic through `points` (increasing x): zero at
/// local extrema and a weighted harmonic mean of the neighboring secant slopes
/// elsewhere. Each slope is at most three times either secant, so every Bézier
/// control point lies between the two levels it connects and the curve never
/// leaves the range of its data.
fn monotone_tangents(points: &[[f32; 2]]) -> Vec<f32> {
    let steps: Vec<f32> = points.windows(2).map(|p| p[1][0] - p[0][0]).collect();
    let slopes: Vec<f32> = points
        .windows(2)
        .zip(&steps)
        .map(|(p, step)| (p[1][1] - p[0][1]) / step)
        .collect();
    let mut tangents = vec![0.0; points.len()];
    tangents[0] = slopes[0];
    tangents[points.len() - 1] = slopes[slopes.len() - 1];
    for index in 1..points.len() - 1 {
        let (before, after) = (slopes[index - 1], slopes[index]);
        if before * after > 0.0 {
            let w1 = 2.0 * steps[index] + steps[index - 1];
            let w2 = steps[index] + 2.0 * steps[index - 1];
            tangents[index] = (w1 + w2) / (w1 / before + w2 / after);
        }
    }
    tangents
}

/// Appends the cubic segments through `points` after the first one.
fn curve(path: &mut PathBuilder, points: &[[f32; 2]], tangents: &[f32]) {
    for index in 0..points.len() - 1 {
        let [x0, y0] = points[index];
        let [x1, y1] = points[index + 1];
        let third = (x1 - x0) / 3.0;
        path.cubic_to(
            x0 + third,
            y0 + tangents[index] * third,
            x1 - third,
            y1 - tangents[index + 1] * third,
            x1,
            y1,
        );
    }
}
