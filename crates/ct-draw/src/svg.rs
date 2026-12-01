//! Renders embedded SVG paths in viewport coordinates, without resolving resources.
use ct_model::lottie::{LottieArtwork, LottieLayer, MAX_DIRECT_ANIMATED_GROUPS};
use ct_model::svg::{SvgArtwork, SvgCap, SvgCommand, SvgJoin, SvgPaint, SvgShape};
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Paint, PathBuilder, PathStroker, Pixmap, PixmapPaint,
    Stroke, StrokeDash, Transform,
};

use crate::Raster;

const MAX_EDGE: u32 = 8192;
const MAX_PIXELS: u32 = 16_777_216;

mod clip_rect;
mod gradient;
mod lottie_group_motion;

pub fn raster_size(viewport: [u32; 2], scale: f32, texture_limit: u32) -> Option<[u32; 2]> {
    let [width, height] = viewport.map(f64::from);
    let edge = f64::from(texture_limit.min(MAX_EDGE));
    if width <= 0.0 || height <= 0.0 || edge == 0.0 || !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    let scale = f64::from(scale)
        .min(edge / width.max(height))
        .min((f64::from(MAX_PIXELS) / (width * height)).sqrt());
    Some(viewport.map(|v| (f64::from(v) * scale).floor().max(1.0) as u32))
}

fn paint(paint: SvgPaint) -> Paint<'static> {
    let [r, g, b, a] = paint.color();
    let mut out = Paint::default();
    out.set_color_rgba8(r, g, b, (f32::from(a) * paint.opacity).round() as u8);
    out
}

pub fn rasterize(artwork: &SvgArtwork, [width, height]: [u32; 2]) -> Option<Raster> {
    artwork.validate().ok()?;
    let (mut pixmap, scale) = surface(artwork.viewport, width, height)?;
    // At most one extra reused SVG surface. Ranges are nonempty, ordered and
    // disjoint before indexing, so no recursive full-size scratch is needed.
    let mut scratch: Option<Pixmap> = None;
    let mut clip_mask: Option<Mask> = None;
    let mut first = 0;
    for group in &artwork.opacity_groups {
        draw_svg_range(
            &mut pixmap,
            artwork,
            scale,
            first..group.first_shape,
            &mut clip_mask,
        )?;
        if group.opacity == 1.0 {
            draw_svg_range(
                &mut pixmap,
                artwork,
                scale,
                group.first_shape..group.end_shape,
                &mut clip_mask,
            )?;
        } else if group.opacity > 0.0 {
            if scratch.is_none() {
                scratch = Some(Pixmap::new(width, height)?);
            }
            let pixels = scratch.as_mut()?;
            pixels.fill(Color::TRANSPARENT);
            draw_svg_range(
                pixels,
                artwork,
                scale,
                group.first_shape..group.end_shape,
                &mut clip_mask,
            )?;
            pixmap.draw_pixmap(
                0,
                0,
                pixels.as_ref(),
                &PixmapPaint {
                    opacity: group.opacity as f32,
                    ..PixmapPaint::default()
                },
                Transform::identity(),
                None,
            );
        }
        first = group.end_shape;
    }
    draw_svg_range(
        &mut pixmap,
        artwork,
        scale,
        first..artwork.shapes.len(),
        &mut clip_mask,
    )?;
    Some(finish(pixmap))
}

fn draw_svg_range(
    pixmap: &mut Pixmap,
    artwork: &SvgArtwork,
    scale: Transform,
    range: std::ops::Range<usize>,
    clip_mask: &mut Option<Mask>,
) -> Option<()> {
    for (offset, shape) in artwork.shapes.get(range.clone())?.iter().enumerate() {
        let index = range.start + offset;
        if let Ok(at) = artwork
            .clip_rects
            .binary_search_by_key(&index, |clip| clip.shape)
        {
            let mask = clip_rect::prepare(
                clip_mask,
                &artwork.clip_rects[at],
                shape,
                scale,
                [pixmap.width(), pixmap.height()],
            )?;
            draw_shape_paints_masked(
                pixmap,
                shape,
                scale,
                shape.fill.map(|fill| fill.paint),
                shape.stroke.map(|stroke| stroke.paint),
                &artwork.gradients,
                Some(mask),
            )?;
        } else {
            // Reused masks never leak into the exact existing unclipped path.
            draw_shape(pixmap, shape, scale, &artwork.gradients)?;
        }
    }
    Some(())
}

/// Allocation-free validity of the new direct-group/local matrix samples.
/// Uses the exact authored frame and skips only layers/ranges the raster skips.
/// Other SVG/Lottie fallback or allocation failures retain their old policy.
pub fn lottie_group_motion_sample_valid(artwork: &LottieArtwork, frame: i32) -> bool {
    if !(artwork.in_frame..artwork.out_frame).contains(&frame) {
        return false;
    }
    let frame = f64::from(frame);
    for layer in &artwork.layers {
        if !(layer.in_frame..layer.out_frame).contains(&frame)
            || layer.opacity_at(frame) == Some(0.0)
        {
            continue;
        }
        if layer.transform_groups.len() > MAX_DIRECT_ANIMATED_GROUPS {
            return false;
        }
        let mut end = 0;
        for group in &layer.transform_groups {
            if group.first_shape < end
                || group.first_shape >= group.end_shape
                || group.end_shape > layer.shapes.len()
            {
                return false;
            }
            end = group.end_shape;
            for index in group.first_shape..group.end_shape {
                if layer.opacity_groups.iter().any(|opacity| {
                    opacity.opacity_at(frame) == Some(0.0)
                        && (opacity.first_shape..opacity.end_shape).contains(&index)
                }) {
                    continue;
                }
                if lottie_group_motion::matrix_at(&layer.shapes[index], &group.transform, frame)
                    .is_none()
                {
                    return false;
                }
            }
        }
    }
    true
}

pub fn rasterize_lottie(
    artwork: &LottieArtwork,
    frame: i32,
    [width, height]: [u32; 2],
) -> Option<Raster> {
    artwork.validate().ok()?;
    if !(artwork.in_frame..artwork.out_frame).contains(&frame) {
        return None;
    }
    let frame = f64::from(frame);
    let (mut pixmap, scale) = surface(artwork.viewport, width, height)?;
    // At most two extra bounded rasters: one reused layer surface and one reused
    // group surface. Group count never creates additional full-size surfaces.
    let mut scratch: Option<Pixmap> = None;
    let mut group_scratch: Option<Pixmap> = None;
    for layer in &artwork.layers {
        if (layer.in_frame..layer.out_frame).contains(&frame) {
            let opacity = layer.opacity_at(frame)?;
            if opacity == 0.0 {
                continue;
            }
            let [a, b, c, d, e, f] = layer.transform.matrix_at(frame)?.map(|value| value as f32);
            let transform = Transform::from_row(a, b, c, d, e, f).post_concat(scale);
            if opacity == 1.0 {
                draw_lottie_shapes(&mut pixmap, layer, frame, transform, &mut group_scratch)?;
            } else {
                if scratch.is_none() {
                    scratch = Some(Pixmap::new(width, height)?);
                }
                let pixels = scratch.as_mut()?;
                pixels.fill(Color::TRANSPARENT);
                draw_lottie_shapes(pixels, layer, frame, transform, &mut group_scratch)?;
                // Preserve shape overlap and paint alpha inside the layer, then
                // apply layer opacity once over everything already composited.
                pixmap.draw_pixmap(
                    0,
                    0,
                    pixels.as_ref(),
                    &PixmapPaint {
                        opacity: opacity as f32,
                        ..PixmapPaint::default()
                    },
                    Transform::identity(),
                    None,
                );
            }
        }
    }
    Some(finish(pixmap))
}

fn surface(viewport: [u32; 2], width: u32, height: u32) -> Option<(Pixmap, Transform)> {
    if width > MAX_EDGE || height > MAX_EDGE || width.checked_mul(height)? > MAX_PIXELS {
        return None;
    }
    let pixmap = Pixmap::new(width, height)?;
    let sx = width as f32 / viewport[0] as f32;
    let sy = height as f32 / viewport[1] as f32;
    Some((pixmap, Transform::from_scale(sx, sy)))
}

fn draw_shape(
    pixmap: &mut Pixmap,
    shape: &SvgShape,
    outer: Transform,
    gradients: &[ct_model::svg::SvgGradient],
) -> Option<()> {
    draw_shape_paints(
        pixmap,
        shape,
        outer,
        shape.fill.map(|fill| fill.paint),
        shape.stroke.map(|stroke| stroke.paint),
        gradients,
    )
}

fn draw_lottie_shapes(
    pixmap: &mut Pixmap,
    layer: &LottieLayer,
    frame: f64,
    outer: Transform,
    scratch: &mut Option<Pixmap>,
) -> Option<()> {
    let mut first = 0;
    for group in &layer.opacity_groups {
        draw_lottie_range(pixmap, layer, frame, outer, first..group.first_shape)?;
        let opacity = group.opacity_at(frame)?;
        if opacity == 1.0 {
            draw_lottie_range(
                pixmap,
                layer,
                frame,
                outer,
                group.first_shape..group.end_shape,
            )?;
        } else if opacity > 0.0 {
            if scratch.is_none() {
                *scratch = Some(Pixmap::new(pixmap.width(), pixmap.height())?);
            }
            let pixels = scratch.as_mut()?;
            pixels.fill(Color::TRANSPARENT);
            draw_lottie_range(
                pixels,
                layer,
                frame,
                outer,
                group.first_shape..group.end_shape,
            )?;
            // Composite all child geometry/paint first. Applying alpha to each
            // child would expose earlier children in their shared overlap.
            pixmap.draw_pixmap(
                0,
                0,
                pixels.as_ref(),
                &PixmapPaint {
                    opacity: opacity as f32,
                    ..PixmapPaint::default()
                },
                Transform::identity(),
                None,
            );
        }
        first = group.end_shape;
    }
    draw_lottie_range(pixmap, layer, frame, outer, first..layer.shapes.len())
}

fn draw_lottie_range(
    pixmap: &mut Pixmap,
    layer: &LottieLayer,
    frame: f64,
    outer: Transform,
    range: std::ops::Range<usize>,
) -> Option<()> {
    for index in range {
        let shape = &layer.shapes[index];
        let fill = if shape.fill.is_some() {
            Some(layer.paint_at(index, false, frame)?)
        } else {
            None
        };
        let stroke = if shape.stroke.is_some() {
            Some(layer.paint_at(index, true, frame)?)
        } else {
            None
        };
        let outer = if let Some(group) = layer
            .transform_groups
            .iter()
            .find(|group| (group.first_shape..group.end_shape).contains(&index))
        {
            let matrix = lottie_group_motion::matrix_at(shape, &group.transform, frame)?;
            let [a, b, c, d, e, f] = matrix.map(|value| value as f32);
            let sampled = Transform::from_row(a, b, c, d, e, f).post_concat(outer);
            let [a, b, c, d, e, f] = shape.transform.map(|value| value as f32);
            if !Transform::from_row(a, b, c, d, e, f)
                .post_concat(sampled)
                .is_finite()
            {
                return None;
            }
            sampled
        } else {
            outer
        };
        draw_shape_paints(pixmap, shape, outer, fill, stroke, &[])?;
    }
    Some(())
}

fn draw_shape_paints(
    pixmap: &mut Pixmap,
    shape: &SvgShape,
    outer: Transform,
    fill_paint: Option<SvgPaint>,
    stroke_paint: Option<SvgPaint>,
    gradients: &[ct_model::svg::SvgGradient],
) -> Option<()> {
    draw_shape_paints_masked(
        pixmap,
        shape,
        outer,
        fill_paint,
        stroke_paint,
        gradients,
        None,
    )
}

fn draw_shape_paints_masked(
    pixmap: &mut Pixmap,
    shape: &SvgShape,
    outer: Transform,
    fill_paint: Option<SvgPaint>,
    stroke_paint: Option<SvgPaint>,
    gradients: &[ct_model::svg::SvgGradient],
    mask: Option<&Mask>,
) -> Option<()> {
    let [a, b, c, d, e, f] = shape.transform.map(|value| value as f32);
    let transform = Transform::from_row(a, b, c, d, e, f).post_concat(outer);
    let mut path = PathBuilder::new();
    for command in &shape.path {
        match *command {
            SvgCommand::Move([x, y]) => path.move_to(x as f32, y as f32),
            SvgCommand::Line([x, y]) => path.line_to(x as f32, y as f32),
            SvgCommand::Quad([x, y], [u, v]) => {
                path.quad_to(x as f32, y as f32, u as f32, v as f32);
            }
            SvgCommand::Cubic([x, y], [u, v], [s, t]) => {
                path.cubic_to(x as f32, y as f32, u as f32, v as f32, s as f32, t as f32);
            }
            SvgCommand::Close => path.close(),
        }
    }
    let Some(path) = path.finish() else {
        return Some(());
    };
    if let (Some(fill), Some(fill_paint)) = (shape.fill, fill_paint) {
        let rule = if fill.even_odd {
            FillRule::EvenOdd
        } else {
            FillRule::Winding
        };
        pixmap.fill_path(
            &path,
            &gradient::paint(fill_paint, gradients, transform)?,
            rule,
            transform,
            mask,
        );
    }
    if let (Some(stroke), Some(stroke_paint)) = (
        shape.stroke.filter(|stroke| stroke.width > 0.0),
        stroke_paint,
    ) {
        let dash = if let Some(pattern) = stroke.dash {
            // Dashes are measured on the local path, before this affine and
            // raster transform. Bound the actual driver-facing coefficients and
            // approximation scale as well as the model's total dash-work guard.
            if [
                transform.sx,
                transform.kx,
                transform.ky,
                transform.sy,
                transform.tx,
                transform.ty,
            ]
            .iter()
            .any(|value| !value.is_finite() || value.abs() > 1.0e12)
                || PathStroker::compute_resolution_scale(&transform) > 1.0e12
            {
                return None;
            }
            Some(StrokeDash::new(
                pattern
                    .lengths()
                    .iter()
                    .copied()
                    .cycle()
                    .take(pattern.normalized_count())
                    .map(|value| value as f32)
                    .collect(),
                pattern.offset() as f32,
            )?)
        } else {
            None
        };
        let style = Stroke {
            width: stroke.width as f32,
            miter_limit: stroke.miter_limit as f32,
            line_cap: match stroke.cap {
                SvgCap::Butt => LineCap::Butt,
                SvgCap::Round => LineCap::Round,
                SvgCap::Square => LineCap::Square,
            },
            line_join: match stroke.join {
                SvgJoin::Miter => LineJoin::Miter,
                SvgJoin::Round => LineJoin::Round,
                SvgJoin::Bevel => LineJoin::Bevel,
            },
            dash,
        };
        pixmap.stroke_path(
            &path,
            &gradient::paint(stroke_paint, gradients, transform)?,
            &style,
            transform,
            mask,
        );
    }
    Some(())
}

fn finish(pixmap: Pixmap) -> Raster {
    Raster {
        width: pixmap.width(),
        height: pixmap.height(),
        rgba: pixmap.take(),
        margin: 0.0,
    }
}

#[cfg(test)]
mod dash_tests;
#[cfg(test)]
mod gradient_tests;

#[cfg(test)]
mod focal_tests;
#[cfg(test)]
mod lottie_animated_group_opacity_tests;
#[cfg(test)]
mod lottie_combined_group_tests;
#[cfg(test)]
mod lottie_group_motion_tests;
#[cfg(test)]
mod lottie_group_opacity_tests;
#[cfg(test)]
mod lottie_opacity_tests;
#[cfg(test)]
mod lottie_paint_opacity_tests;
#[cfg(test)]
mod lottie_paint_tests;
#[cfg(test)]
mod radial_tests;

#[cfg(test)]
mod stop_opacity_tests;

#[cfg(test)]
mod clip_rect_tests;
