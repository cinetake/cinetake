//! One reused alpha mask, moved by exactly the referencing leaf's affine.
use ct_model::svg::{SvgClipRect, SvgShape};
use tiny_skia::{FillRule, Mask, PathBuilder, Point, Transform};

pub(super) fn prepare<'a>(
    scratch: &'a mut Option<Mask>,
    clip: &SvgClipRect,
    shape: &SvgShape,
    outer: Transform,
    size: [u32; 2],
) -> Option<&'a Mask> {
    clip.validate().ok()?;
    let [a, b, c, d, e, f] = shape.transform.map(|value| value as f32);
    let transform = Transform::from_row(a, b, c, d, e, f).post_concat(outer);
    if !transform.is_finite()
        || !transform
            .invert()
            .is_some_and(|inverse| inverse.is_finite())
    {
        return None;
    }
    let [x, y, width, height] = clip.rect;
    let [left, top, right, bottom] = [x, y, x + width, y + height].map(|value| value as f32);
    let mut points = [
        Point::from_xy(left, top),
        Point::from_xy(right, top),
        Point::from_xy(right, bottom),
        Point::from_xy(left, bottom),
    ];
    transform.map_points(&mut points);
    if !points
        .iter()
        .all(|point| point.x.is_finite() && point.y.is_finite())
        || (0..4).any(|i| points[i] == points[(i + 1) % 4])
    {
        return None;
    }
    let [p, q, _, s] = points;
    if (f64::from(q.x) - f64::from(p.x)) * (f64::from(s.y) - f64::from(p.y))
        - (f64::from(q.y) - f64::from(p.y)) * (f64::from(s.x) - f64::from(p.x))
        == 0.0
    {
        return None;
    }
    let mut path = PathBuilder::new();
    path.move_to(left, top);
    path.line_to(right, top);
    path.line_to(right, bottom);
    path.line_to(left, bottom);
    path.close();
    let path = path.finish()?;
    if scratch.is_none() {
        *scratch = Some(Mask::new(size[0], size[1])?);
    }
    let mask = scratch.as_mut()?;
    if [mask.width(), mask.height()] != size {
        return None;
    }
    mask.clear();
    mask.fill_path(&path, FillRule::Winding, true, transform);
    Some(mask)
}
