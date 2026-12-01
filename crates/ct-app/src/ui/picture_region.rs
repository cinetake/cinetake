//! Canvas editor of a clip's freeze region: its outline and handles over the clip, and
//! the geometry of dragging them (pure functions, tested below).
//!
//! A region is stored as fractions of the clip's uncropped picture in display
//! orientation ([`FreezeRegion::rect`]: left, top, width, height). That is the unit
//! square `Placement::full_transform` maps to the canvas, so the handles follow the
//! clip's position, scale, rotation and crop, and media stored turned, with no extra
//! cases.

use ct_engine::composition::{base_size, placement};
use ct_model::effects::{FreezeRegion, MaskShape};
use ct_model::{ClipId, Time};
use ct_render::Affine2;
use egui::{
    Align2, Color32, CursorIcon, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, vec2,
};

use crate::app::EditorApp;

mod editor;
pub use editor::{begin_edit, owns_canvas};

/// Smallest width and height of a region (fraction of the picture).
pub const MIN_SIZE: f32 = 0.01;

/// How close (screen points) the pointer must be to a handle to grab it.
pub const REACH: f32 = 9.0;

/// Part of a region the pointer holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grab {
    /// Corner 0..4: top left, top right, bottom right, bottom left.
    Corner(usize),
    /// Middle of side 0..4: top, right, bottom, left.
    Edge(usize),
    /// Inside the region: moves it.
    Body,
}

/// The eight handles, clockwise from the top left corner.
pub const HANDLES: [Grab; 8] = [
    Grab::Corner(0),
    Grab::Edge(0),
    Grab::Corner(1),
    Grab::Edge(1),
    Grab::Corner(2),
    Grab::Edge(2),
    Grab::Corner(3),
    Grab::Edge(3),
];

/// `full` (picture fractions → canvas pixels) followed by the canvas view (canvas
/// pixels → screen points: `origin + p · scale`).
pub fn screen_map(full: Affine2, origin: Pos2, scale: f32) -> Affine2 {
    Affine2 {
        a: full.a * scale,
        b: full.b * scale,
        c: full.c * scale,
        d: full.d * scale,
        tx: origin.x + full.tx * scale,
        ty: origin.y + full.ty * scale,
    }
}

/// Picture position (fractions) of `grab` on the region `rect` (left, top, width,
/// height); the body is its centre.
pub fn handle_point(rect: [f32; 4], grab: Grab) -> [f32; 2] {
    let [left, top, width, height] = rect;
    let (right, bottom) = (left + width, top + height);
    let (mid_x, mid_y) = (left + width / 2.0, top + height / 2.0);
    match grab {
        Grab::Corner(0) => [left, top],
        Grab::Corner(1) => [right, top],
        Grab::Corner(2) => [right, bottom],
        Grab::Corner(_) => [left, bottom],
        Grab::Edge(0) => [mid_x, top],
        Grab::Edge(1) => [right, mid_y],
        Grab::Edge(2) => [mid_x, bottom],
        Grab::Edge(_) => [left, mid_y],
        Grab::Body => [mid_x, mid_y],
    }
}

fn screen_point(map: &Affine2, p: [f32; 2]) -> Pos2 {
    let [x, y] = map.apply(p[0], p[1]);
    Pos2::new(x, y)
}

/// The part of the region `rect` at screen point `p`, with `map` from picture
/// fractions to the screen: the nearest handle within `reach`, else the body when `p`
/// lies inside the region's rectangle.
pub fn hit(rect: [f32; 4], map: &Affine2, p: Pos2, reach: f32) -> Option<Grab> {
    let handle = HANDLES
        .into_iter()
        .map(|grab| {
            (
                grab,
                screen_point(map, handle_point(rect, grab)).distance(p),
            )
        })
        .filter(|(_, distance)| *distance <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(grab, _)| grab);
    handle.or_else(|| {
        let [u, v] = map.invert([p.x, p.y])?;
        let [left, top, width, height] = rect;
        let inside = (left..=left + width).contains(&u) && (top..=top + height).contains(&v);
        inside.then_some(Grab::Body)
    })
}

/// Whether a dragged side at `moved` lies before (left of or above) the side that
/// stays at `fixed`; where they meet, the side it started on (`was_before`).
fn before(fixed: f32, moved: f32, was_before: bool) -> bool {
    if moved == fixed {
        was_before
    } else {
        moved < fixed
    }
}

/// One axis of a resize: the side at `fixed` stays and the other follows the pointer
/// to `moved`. Returns the sorted ends, at least [`MIN_SIZE`] apart and inside 0..=1.
fn span(fixed: f32, moved: f32, was_before: bool) -> (f32, f32) {
    let fixed = fixed.clamp(0.0, 1.0);
    let moved = moved.clamp(0.0, 1.0);
    if before(fixed, moved, was_before) {
        let start = moved.min(fixed - MIN_SIZE).max(0.0);
        (start, fixed.max(start + MIN_SIZE))
    } else {
        let end = moved.max(fixed + MIN_SIZE).min(1.0);
        (fixed.min(end - MIN_SIZE), end)
    }
}

/// A resize that keeps the ratio of `size` (width, height) from the point `fixed`:
/// the scale factor and the directions it grows in from there (towards the right or
/// bottom when `true`). It grows by `wanted` in the directions `ahead`, as far as the
/// picture's edges allow and at least to [`MIN_SIZE`]. Where not even that fits (a
/// region flipped against the picture's edge), it keeps the minimum size in the
/// directions `was_ahead`, on the side it started on.
fn aspect_resize(
    size: [f32; 2],
    fixed: [f32; 2],
    ahead: [bool; 2],
    was_ahead: [bool; 2],
    wanted: f32,
) -> (f32, [bool; 2]) {
    let room = |directions: [bool; 2]| {
        let free = |axis: usize| {
            let free = if directions[axis] {
                1.0 - fixed[axis]
            } else {
                fixed[axis]
            };
            free.max(0.0) / size[axis]
        };
        free(0).min(free(1))
    };
    let smallest = (MIN_SIZE / size[0]).max(MIN_SIZE / size[1]);
    let room_ahead = room(ahead);
    if room_ahead >= smallest {
        (wanted.min(room_ahead).max(smallest), ahead)
    } else {
        (smallest, was_ahead)
    }
}

/// The region after dragging `grab` of `base` by `delta` (picture fractions). The body
/// moves; a corner or an edge follows the pointer while the opposite side stays, and a
/// region dragged past that side flips. `keep_aspect` (Shift) keeps the width-to-height
/// ratio of `base`. The result is at least [`MIN_SIZE`] wide and high and inside the
/// picture.
pub fn drag(base: [f32; 4], grab: Grab, delta: [f32; 2], keep_aspect: bool) -> [f32; 4] {
    let size = [base[2].clamp(MIN_SIZE, 1.0), base[3].clamp(MIN_SIZE, 1.0)];
    // The region as it is, inside the picture.
    let inside = [
        base[0].clamp(0.0, 1.0 - size[0]),
        base[1].clamp(0.0, 1.0 - size[1]),
        size[0],
        size[1],
    ];
    match grab {
        Grab::Body => [
            (inside[0] + delta[0]).clamp(0.0, 1.0 - size[0]),
            (inside[1] + delta[1]).clamp(0.0, 1.0 - size[1]),
            size[0],
            size[1],
        ],
        Grab::Corner(i) => {
            let corner = handle_point(base, Grab::Corner(i % 4));
            let fixed = handle_point(base, Grab::Corner((i + 2) % 4));
            let moved = [corner[0] + delta[0], corner[1] + delta[1]];
            let was_before = [corner[0] < fixed[0], corner[1] < fixed[1]];
            if !keep_aspect {
                let (x0, x1) = span(fixed[0], moved[0], was_before[0]);
                let (y0, y1) = span(fixed[1], moved[1], was_before[1]);
                return [x0, y0, x1 - x0, y1 - y0];
            }
            let fixed = fixed.map(|v| v.clamp(0.0, 1.0));
            let ahead = [0, 1].map(|a| !before(fixed[a], moved[a], was_before[a]));
            // The larger of the two changes wins.
            let wanted =
                ((moved[0] - fixed[0]).abs() / size[0]).max((moved[1] - fixed[1]).abs() / size[1]);
            let was_ahead = was_before.map(|b| !b);
            let (factor, ahead) = aspect_resize(size, fixed, ahead, was_ahead, wanted);
            let [w, h] = [size[0] * factor, size[1] * factor];
            let x = if ahead[0] { fixed[0] } else { fixed[0] - w };
            let y = if ahead[1] { fixed[1] } else { fixed[1] - h };
            // Only a region that reached beyond the picture (from a file) can still
            // stick out here.
            [x.clamp(0.0, 1.0 - w), y.clamp(0.0, 1.0 - h), w, h]
        }
        Grab::Edge(i) => {
            let i = i % 4;
            // The top and bottom sides move along y, the right and left ones along x.
            let axis = if i % 2 == 0 { 1 } else { 0 };
            let other = 1 - axis;
            let side = handle_point(base, Grab::Edge(i))[axis];
            let fixed = handle_point(base, Grab::Edge((i + 2) % 4))[axis];
            let moved = side + delta[axis];
            let mut rect = inside;
            if !keep_aspect {
                let (start, end) = span(fixed, moved, side < fixed);
                rect[axis] = start;
                rect[axis + 2] = end - start;
                return rect;
            }
            // The other side scales with it about its middle.
            let fixed = fixed.clamp(0.0, 1.0);
            let ahead = !before(fixed, moved.clamp(0.0, 1.0), side < fixed);
            let mut directions = [true; 2];
            directions[axis] = ahead;
            let mut started = [true; 2];
            started[axis] = side >= fixed;
            // Across, the region may use the whole picture.
            let mut from = [0.0; 2];
            from[axis] = fixed;
            let wanted = (moved - fixed).abs() / size[axis];
            let (factor, directions) = aspect_resize(size, from, directions, started, wanted);
            let length = size[axis] * factor;
            let start = if directions[axis] {
                fixed
            } else {
                fixed - length
            };
            // Only a region that reached beyond the picture (from a file) can still
            // stick out here.
            rect[axis] = start.clamp(0.0, 1.0 - length);
            rect[axis + 2] = length;
            let across = size[other] * factor;
            let middle = inside[other] + size[other] / 2.0;
            rect[other] = (middle - across / 2.0).clamp(0.0, 1.0 - across);
            rect[other + 2] = across;
            rect
        }
    }
}

/// Segments of an ellipse, and of each rounded corner's quarter.
const ELLIPSE_SEGMENTS: usize = 64;
const CORNER_SEGMENTS: usize = 16;

/// Screen outline of a region where the engine's frozen pixels end: the rectangle with
/// its rounded corners or the ellipse, as a closed polyline (the first point repeats
/// at the end). `base` is the picture's size on the canvas at the clip's scale 1, the
/// unit of the corner radius.
pub fn outline(region: &FreezeRegion, base: [f32; 2], map: &Affine2) -> Vec<Pos2> {
    contour(region, base, 0.0, map)
}

/// Screen polyline of a region's points at the engine's distance `offset` from its
/// outline (canvas pixels at the clip's scale 1, negative inside): the outline at 0,
/// the ends of a soft edge at ± half its width. Closed; empty where nothing is left
/// inside.
///
/// The engine (`ct_engine::freeze_region`) measures in decoded pixels, which are the
/// picture's canvas pixels at scale 1 times one factor (turned with the media), so the
/// shapes are worked out in those pixels and then become picture fractions.
pub fn contour(region: &FreezeRegion, base: [f32; 2], offset: f32, map: &Affine2) -> Vec<Pos2> {
    let base = base.map(|v| v.max(1.0));
    let [left, top, width, height] = region.rect;
    let centre = [
        (left + width / 2.0) * base[0],
        (top + height / 2.0) * base[1],
    ];
    let half = [
        (width * base[0] / 2.0).max(0.0),
        (height * base[1] / 2.0).max(0.0),
    ];
    let point =
        |x: f32, y: f32| screen_point(map, [(centre[0] + x) / base[0], (centre[1] + y) / base[1]]);
    let mut points: Vec<Pos2> = match region.shape {
        MaskShape::Rectangle => {
            // A rounded box as the engine's: the radius at most half the shorter side.
            // Its points at a distance form a rounded box again, with the radius
            // changed by as much (down to sharp corners inside).
            let radius = region.radius.max(0.0).min(half[0].min(half[1]));
            let (hx, hy) = (half[0] + offset, half[1] + offset);
            if hx <= 0.0 || hy <= 0.0 {
                return Vec::new();
            }
            let r = (radius + offset).max(0.0).min(hx.min(hy));
            if r <= 0.0 {
                [(-hx, -hy), (hx, -hy), (hx, hy), (-hx, hy)]
                    .into_iter()
                    .map(|(x, y)| point(x, y))
                    .collect()
            } else {
                // Clockwise from the top left corner's arc, each quarter from its
                // side before to its side after.
                let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
                corners
                    .into_iter()
                    .enumerate()
                    .flat_map(|(i, (sx, sy))| {
                        let (cx, cy) = (sx * (hx - r), sy * (hy - r));
                        (0..=CORNER_SEGMENTS).map(move |k| {
                            let angle = (i as f32 + 2.0 + k as f32 / CORNER_SEGMENTS as f32)
                                * std::f32::consts::FRAC_PI_2;
                            (cx + r * angle.cos(), cy + r * angle.sin())
                        })
                    })
                    .map(|(x, y)| point(x, y))
                    .collect()
            }
        }
        MaskShape::Ellipse => {
            let r = half.map(|v| v.max(1e-3));
            // The engine's distance is smallest at the centre.
            if offset <= -r[0].min(r[1]) {
                return Vec::new();
            }
            (0..ELLIPSE_SEGMENTS)
                .map(|k| {
                    // Rays through the ellipse's points at even parametric angles,
                    // which spread along its whole outline; rays at even angles about
                    // the centre would bunch where it is narrow and cut off its long
                    // ends.
                    let angle = k as f32 / ELLIPSE_SEGMENTS as f32 * std::f32::consts::TAU;
                    let (sin, cos) = angle.sin_cos();
                    let ray = vec2(r[0] * cos, r[1] * sin).normalized();
                    let (cos, sin) = (ray.x, ray.y);
                    // Along this ray from the centre the engine's distance at `s` is
                    // a·(s·a − 1)/b.
                    let a = (cos / r[0]).hypot(sin / r[1]);
                    let b = (cos / (r[0] * r[0])).hypot(sin / (r[1] * r[1]));
                    let s = ((1.0 + offset * b / a) / a).max(0.0);
                    point(s * cos, s * sin)
                })
                .collect()
        }
    };
    points.push(points[0]);
    points
}

/// Pointer shape over a part of a region, with `map` from picture fractions to the
/// screen: for a handle, the resize cursor nearest to the direction it moves in on
/// screen, which turns with the clip.
pub fn cursor(grab: Grab, map: &Affine2) -> CursorIcon {
    // Outwards from the region in picture axes.
    let (x, y) = match grab {
        Grab::Body => return CursorIcon::Move,
        Grab::Corner(i) => [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)][i % 4],
        Grab::Edge(i) => [(0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)][i % 4],
    };
    // Each picture axis as a unit on screen, so that a corner points between its
    // sides whatever the picture's or the region's shape.
    let along =
        egui::vec2(map.a, map.b).normalized() * x + egui::vec2(map.c, map.d).normalized() * y;
    let degrees = along.y.atan2(along.x).to_degrees().rem_euclid(180.0);
    match (degrees / 45.0).round() as i32 % 4 {
        0 => CursorIcon::ResizeHorizontal,
        1 => CursorIcon::ResizeNwSe,
        2 => CursorIcon::ResizeVertical,
        _ => CursorIcon::ResizeNeSw,
    }
}

/// Ends canvas editing once its clip is no longer the only selected clip or has lost
/// its freeze region. (While the region is on the canvas, Esc ends it first and keeps
/// the clip selected; see `EditorApp::handle_shortcuts`.)
pub fn sync(app: &mut EditorApp) {
    let Some(id) = app.state.canvas.region_edit else {
        return;
    };
    let has_region = app
        .project()
        .timeline
        .clip(id)
        .is_some_and(|c| c.effects.freeze.is_some());
    if app.state.selection.as_slice() != [id] || !has_region {
        app.state.canvas.region_edit = None;
    }
}

/// Outline and handle color: ice blue, apart from the accent of the clip's own handles.
const ICE: Color32 = Color32::from_rgb(0x7D, 0xD3, 0xFC);

/// Side of a drawn handle (screen points).
const HANDLE: f32 = 8.0;

/// The freeze region being edited on the canvas, as drawn this frame.
#[derive(Debug, Clone, Copy)]
pub struct RegionEditor {
    pub clip: ClipId,
    pub region: FreezeRegion,
    /// The picture's size on the canvas at the clip's scale 1 (the unit of the
    /// region's corner radius and soft edge).
    pub base: [f32; 2],
    /// Picture fractions → screen points.
    pub map: Affine2,
}

impl RegionEditor {
    /// The editor of `clip`'s region when canvas editing is on for it and the clip is
    /// drawn at `t`; `origin` and `scale` map canvas pixels to screen points.
    pub fn of(app: &EditorApp, clip: ClipId, t: Time, origin: Pos2, scale: f32) -> Option<Self> {
        if app.state.canvas.region_edit != Some(clip) {
            return None;
        }
        let project = app.project();
        let track = project.timeline.find(clip)?.track;
        let c = project.timeline.clip(clip)?;
        let region = c.effects.freeze?;
        let pl = placement(project, c, track, t)?;
        Some(Self {
            clip,
            region,
            base: base_size(project, c)?,
            map: screen_map(
                ct_engine::camera::for_track(project, track, t).map_affine(pl.full_transform),
                origin,
                scale,
            ),
        })
    }

    /// The part of the region at screen point `p`.
    pub fn hit(&self, p: Pos2) -> Option<Grab> {
        hit(self.region.rect, &self.map, p, REACH)
    }

    /// Pointer shape over `grab`.
    pub fn cursor(&self, grab: Grab) -> CursorIcon {
        cursor(grab, &self.map)
    }

    /// Picture position (fractions) of screen point `p`.
    pub fn picture_point(&self, p: Pos2) -> Option<[f32; 2]> {
        self.map.invert([p.x, p.y])
    }

    /// A dashed outline over a dark one (visible on any picture) where the frozen
    /// pixels end, the soft edge's extent in faint lines, the eight handles and a
    /// snowflake tag at the top left corner.
    pub fn draw(&self, painter: &Painter) {
        let rect = self.region.rect;
        if self.region.feather > 0.0 {
            // As the engine's soft edge: it fades across the outline.
            let reach = self.region.feather / 2.0;
            for offset in [-reach, reach] {
                let points = contour(&self.region, self.base, offset, &self.map);
                if !points.is_empty() {
                    painter.add(Shape::line(
                        points,
                        Stroke::new(1.0, ICE.gamma_multiply(0.45)),
                    ));
                }
            }
        }
        let points = outline(&self.region, self.base, &self.map);
        painter.add(Shape::line(
            points.clone(),
            Stroke::new(3.0, Color32::from_black_alpha(110)),
        ));
        painter.extend(Shape::dashed_line(&points, Stroke::new(1.5, ICE), 6.0, 4.0));
        for grab in HANDLES {
            let center = screen_point(&self.map, handle_point(rect, grab));
            let r = Rect::from_center_size(center, vec2(HANDLE, HANDLE));
            painter.rect_filled(r, 2, Color32::WHITE);
            painter.rect_stroke(r, 2, Stroke::new(1.5, ICE), StrokeKind::Inside);
        }
        let corner = screen_point(&self.map, handle_point(rect, Grab::Corner(0)));
        let tag = Rect::from_center_size(corner + vec2(12.0, -16.0), vec2(20.0, 18.0));
        painter.rect_filled(tag, 4, Color32::from_black_alpha(150));
        painter.text(
            tag.center(),
            Align2::CENTER_CENTER,
            egui_phosphor::regular::SNOWFLAKE,
            FontId::proportional(13.0),
            ICE,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ct_model::{Clip, ClipSource, MediaId, MediaInfo, MediaItem, Project, VideoStreamInfo};
    use egui::pos2;

    fn close(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-4)
    }

    fn near(a: Pos2, b: Pos2) -> bool {
        a.distance(b) < 0.01
    }

    fn at(map: &Affine2, p: [f32; 2]) -> Pos2 {
        let [x, y] = map.apply(p[0], p[1]);
        pos2(x, y)
    }

    /// A 400 × 200 point picture with its top left corner at (100, 50).
    fn plain() -> Affine2 {
        Affine2::rect([300.0, 150.0], [400.0, 200.0], 0.0)
    }

    const RECT: [f32; 4] = [0.2, 0.3, 0.4, 0.2];

    #[test]
    fn handles_sit_on_the_corners_and_side_middles() {
        let expected = [
            [0.2, 0.3],
            [0.4, 0.3],
            [0.6, 0.3],
            [0.6, 0.4],
            [0.6, 0.5],
            [0.4, 0.5],
            [0.2, 0.5],
            [0.2, 0.4],
        ];
        for (grab, point) in HANDLES.into_iter().zip(expected) {
            let p = handle_point(RECT, grab);
            assert!(
                (p[0] - point[0]).abs() < 1e-6 && (p[1] - point[1]).abs() < 1e-6,
                "{grab:?}: {p:?}"
            );
        }
        assert_eq!(handle_point(RECT, Grab::Body), [0.4, 0.4]);
    }

    #[test]
    fn the_view_follows_the_picture() {
        let map = screen_map(plain(), pos2(10.0, 20.0), 0.5);
        // Canvas (100, 50) is the picture's top left: (10 + 50, 20 + 25) on screen.
        assert!(near(at(&map, [0.0, 0.0]), pos2(60.0, 45.0)));
        assert!(near(at(&map, [1.0, 1.0]), pos2(260.0, 145.0)));
        let back = map.invert([160.0, 95.0]).unwrap();
        assert!((back[0] - 0.5).abs() < 1e-5 && (back[1] - 0.5).abs() < 1e-5);
    }

    #[test]
    fn the_hit_test_prefers_handles_then_the_body() {
        let map = plain();
        // The region spans x 180..340, y 110..150 on the canvas.
        assert_eq!(
            hit(RECT, &map, pos2(181.0, 111.0), REACH),
            Some(Grab::Corner(0))
        );
        assert_eq!(
            hit(RECT, &map, pos2(345.0, 150.0), REACH),
            Some(Grab::Corner(2))
        );
        assert_eq!(
            hit(RECT, &map, pos2(260.0, 104.0), REACH),
            Some(Grab::Edge(0))
        );
        assert_eq!(
            hit(RECT, &map, pos2(340.0, 131.0), REACH),
            Some(Grab::Edge(1))
        );
        assert_eq!(hit(RECT, &map, pos2(300.0, 140.0), REACH), Some(Grab::Body));
        assert_eq!(hit(RECT, &map, pos2(300.0, 170.0), REACH), None);
        assert_eq!(hit(RECT, &map, pos2(100.0, 130.0), REACH), None);
        // On a tiny region the handles overlap: the nearest one wins.
        let tiny = [0.5, 0.5, 0.01, 0.01];
        assert_eq!(
            hit(tiny, &map, pos2(304.5, 152.5), REACH),
            Some(Grab::Corner(2))
        );
        assert_eq!(
            hit(tiny, &map, pos2(300.0, 150.0), REACH),
            Some(Grab::Corner(0))
        );
    }

    #[test]
    fn the_body_moves_and_keeps_its_size() {
        assert!(close(
            drag(RECT, Grab::Body, [0.1, -0.1], false),
            [0.3, 0.2, 0.4, 0.2]
        ));
        // Shift does not change a move.
        assert!(close(
            drag(RECT, Grab::Body, [0.1, -0.1], true),
            [0.3, 0.2, 0.4, 0.2]
        ));
        // Stopped at the picture's edges.
        assert!(close(
            drag(RECT, Grab::Body, [0.9, -0.9], false),
            [0.6, 0.0, 0.4, 0.2]
        ));
        assert!(close(
            drag(RECT, Grab::Body, [-0.5, 0.9], false),
            [0.0, 0.8, 0.4, 0.2]
        ));
    }

    #[test]
    fn corners_resize_against_the_opposite_corner() {
        // Bottom right: the top left stays.
        assert!(close(
            drag(RECT, Grab::Corner(2), [0.1, 0.05], false),
            [0.2, 0.3, 0.5, 0.25]
        ));
        // Top left: the bottom right stays.
        assert!(close(
            drag(RECT, Grab::Corner(0), [-0.1, 0.05], false),
            [0.1, 0.35, 0.5, 0.15]
        ));
        // Top right and bottom left.
        assert!(close(
            drag(RECT, Grab::Corner(1), [0.1, -0.1], false),
            [0.2, 0.2, 0.5, 0.3]
        ));
        assert!(close(
            drag(RECT, Grab::Corner(3), [0.1, 0.1], false),
            [0.3, 0.3, 0.3, 0.3]
        ));
    }

    #[test]
    fn edges_move_one_side() {
        assert!(close(
            drag(RECT, Grab::Edge(0), [0.3, -0.1], false),
            [0.2, 0.2, 0.4, 0.3]
        ));
        assert!(close(
            drag(RECT, Grab::Edge(1), [0.1, 0.3], false),
            [0.2, 0.3, 0.5, 0.2]
        ));
        assert!(close(
            drag(RECT, Grab::Edge(2), [-0.3, 0.1], false),
            [0.2, 0.3, 0.4, 0.3]
        ));
        assert!(close(
            drag(RECT, Grab::Edge(3), [-0.2, 0.0], false),
            [0.0, 0.3, 0.6, 0.2]
        ));
    }

    #[test]
    fn dragging_past_the_opposite_side_flips() {
        // The top left dragged beyond the bottom right corner (0.6, 0.5).
        assert!(close(
            drag(RECT, Grab::Corner(0), [0.5, 0.3], false),
            [0.6, 0.5, 0.1, 0.1]
        ));
        // The left edge dragged beyond the right one.
        assert!(close(
            drag(RECT, Grab::Edge(3), [0.6, 0.0], false),
            [0.6, 0.3, 0.2, 0.2]
        ));
    }

    #[test]
    fn regions_stay_at_least_one_percent() {
        let r = drag(RECT, Grab::Corner(2), [-0.4, -0.2], false);
        assert!(close(r, [0.2, 0.3, MIN_SIZE, MIN_SIZE]), "{r:?}");
        let r = drag(RECT, Grab::Edge(0), [0.0, 0.2], false);
        assert!(close(r, [0.2, 0.49, 0.4, MIN_SIZE]), "{r:?}");
        // No room left at the picture's edge: it still keeps the minimum, inside.
        let edge = [0.995, 0.3, 0.005, 0.2];
        let r = drag(edge, Grab::Edge(1), [0.0, 0.0], false);
        assert!(close(r, [0.99, 0.3, MIN_SIZE, 0.2]), "{r:?}");
    }

    #[test]
    fn regions_stay_inside_the_picture() {
        let r = drag(RECT, Grab::Corner(2), [0.9, 0.9], false);
        assert!(close(r, [0.2, 0.3, 0.8, 0.7]), "{r:?}");
        let r = drag(RECT, Grab::Corner(0), [-0.9, -0.9], false);
        assert!(close(r, [0.0, 0.0, 0.6, 0.5]), "{r:?}");
        // A region that reaches beyond the picture (from a file) comes back inside.
        let outside = [-0.2, 0.9, 0.5, 0.4];
        let r = drag(outside, Grab::Body, [0.0, 0.0], false);
        assert!(close(r, [0.0, 0.6, 0.5, 0.4]), "{r:?}");
    }

    #[test]
    fn shift_keeps_the_aspect_ratio() {
        let ratio = |r: [f32; 4]| r[2] / r[3];
        // The larger movement wins: width 0.4 → 0.6 (×1.5), so the height is 0.3.
        let r = drag(RECT, Grab::Corner(2), [0.2, 0.01], true);
        assert!(close(r, [0.2, 0.3, 0.6, 0.3]), "{r:?}");
        // Height 0.2 → 0.25 (×1.25): the width grows with it, to the left and up from
        // the bottom right corner.
        let r = drag(RECT, Grab::Corner(0), [0.0, -0.05], true);
        assert!(close(r, [0.1, 0.25, 0.5, 0.25]), "{r:?}");
        // Stopped by the picture's edge with the ratio kept: from (0.2, 0.3) the width
        // can reach 0.8, which allows ×2; towards the left only 0.6 (×1.5).
        let r = drag(RECT, Grab::Corner(2), [0.9, 0.0], true);
        assert!(close(r, [0.2, 0.3, 0.8, 0.4]), "{r:?}");
        let r = drag(RECT, Grab::Corner(0), [0.0, -0.2], true);
        assert!(close(r, [0.0, 0.2, 0.6, 0.3]), "{r:?}");
        // An edge with Shift scales the other side about its middle.
        let r = drag(RECT, Grab::Edge(2), [0.0, 0.1], true);
        assert!(close(r, [0.1, 0.3, 0.6, 0.3]), "{r:?}");
        // Shrinking keeps it too, down to the minimum size.
        let r = drag(RECT, Grab::Corner(2), [-0.39, -0.2], true);
        assert!(
            (ratio(r) - 2.0).abs() < 1e-3 && r[3] >= MIN_SIZE - 1e-6,
            "{r:?}"
        );
    }

    /// Whether `r` lies inside the picture and is at least [`MIN_SIZE`] wide and high.
    fn valid(r: [f32; 4]) -> bool {
        let e = 1e-5;
        r[2] >= MIN_SIZE - e
            && r[3] >= MIN_SIZE - e
            && r[0] >= -e
            && r[1] >= -e
            && r[0] + r[2] <= 1.0 + e
            && r[1] + r[3] <= 1.0 + e
    }

    #[test]
    fn shift_flips_only_as_far_as_there_is_room() {
        // Flush with the right edge, the top left corner dragged past the right side:
        // no room beyond it, so the region keeps the minimum size on its own side.
        let flush = [0.6, 0.3, 0.4, 0.2];
        let r = drag(flush, Grab::Corner(0), [0.5, 0.0], true);
        assert!(close(r, [0.98, 0.49, 0.02, 0.01]), "{r:?}");
        // The default region moved into the bottom right corner, flipped there.
        let corner = [0.72, 0.74, 0.28, 0.26];
        let r = drag(corner, Grab::Corner(0), [0.29, 0.27], true);
        assert!(
            close(r, [1.0 - 0.28 / 26.0, 0.99, 0.28 / 26.0, 0.01]),
            "{r:?}"
        );
        // In the top left corner, its bottom right corner dragged past the top left.
        let r = drag([0.0, 0.0, 0.3, 0.2], Grab::Corner(2), [-0.4, -0.3], true);
        assert!(close(r, [0.0, 0.0, 0.015, 0.01]), "{r:?}");
        // With some room beyond the right side, it flips as far as there is room.
        let r = drag([0.5, 0.3, 0.4, 0.2], Grab::Corner(0), [0.6, 0.0], true);
        assert!(close(r, [0.9, 0.45, 0.1, 0.05]), "{r:?}");
        // A narrow column whose bottom side is dragged far above the picture: the
        // minimum keeps it 1 % wide, which is too high to fit above its top side.
        let column = [0.00076, 0.2325, 0.0161, 0.6209];
        let r = drag(column, Grab::Edge(2), [-0.93, -1.11], true);
        assert!(valid(r), "{r:?}");
        assert!((r[1] - column[1]).abs() < 1e-6 && (r[2] - MIN_SIZE).abs() < 1e-6);
        assert!((r[2] / r[3] - column[2] / column[3]).abs() < 1e-4, "{r:?}");
        // Without Shift the same drags stay inside too.
        assert!(valid(drag(flush, Grab::Corner(0), [0.5, 0.0], false)));
        assert!(valid(drag(column, Grab::Edge(2), [-0.93, -1.11], false)));
    }

    /// A deterministic random number generator for the fuzz test: 0 ≤ x < 1.
    struct Random(u64);

    impl Random {
        fn next(&mut self) -> f32 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((self.0 >> 40) as f32) / (1u64 << 24) as f32
        }
    }

    #[test]
    fn every_drag_keeps_the_region_inside_the_picture() {
        let mut random = Random(0x1234_5678);
        let grabs = [Grab::Body].into_iter().chain(HANDLES).collect::<Vec<_>>();
        for _ in 0..100_000 {
            // A clip turned any way and scaled, as the stage maps it.
            let turn = random.next() * 720.0 - 360.0;
            let size = 0.2 + random.next() * 1.2;
            let full = Affine2::rect([960.0, 540.0], [1280.0 * size, 720.0 * size], turn);
            let map = screen_map(full, pos2(40.0, 30.0), 0.5);
            // Regions of any size, often narrow ones or ones flush with the edges.
            let mut length = || {
                let k = random.next();
                MIN_SIZE + k * k * k * (1.0 - MIN_SIZE)
            };
            let (w, h) = (length(), length());
            let mut place = |room: f32| match random.next() {
                k if k < 0.2 => 0.0,
                k if k < 0.4 => room,
                _ => random.next() * room,
            };
            let base = [place(1.0 - w), place(1.0 - h), w, h];
            let grab = grabs[(random.next() * grabs.len() as f32) as usize];
            // The pointer pressed on the grabbed part and moved anywhere around.
            let [x, y] = map.apply(handle_point(base, grab)[0], handle_point(base, grab)[1]);
            let to = [
                random.next() * 1400.0 - 200.0,
                random.next() * 1000.0 - 200.0,
            ];
            let start = map.invert([x, y]).unwrap();
            let end = map.invert(to).unwrap();
            let delta = [end[0] - start[0], end[1] - start[1]];
            for shift in [false, true] {
                let r = drag(base, grab, delta, shift);
                let case = format!("{base:?} {grab:?} by {delta:?}, shift {shift}: {r:?}");
                assert!(valid(r), "{case}");
                if shift && grab != Grab::Body {
                    let ratio = (r[2] / r[3]) / (w / h);
                    assert!((ratio - 1.0).abs() < 1e-3, "ratio: {case}");
                }
            }
        }
    }

    /// The live picture after the engine pastes `region` (frozen = [`STILL`]) into a
    /// 1280 × 720 video stored with `rotation`, the picture's size on the canvas at
    /// scale 1 and the clip's picture → canvas map.
    fn frozen_pixels(region: FreezeRegion, rotation: i32) -> (Vec<u8>, [f32; 2], Affine2) {
        use ct_engine::freeze_region::{StillPatch, apply_still};
        let (mut p, id) = project_with_video([1280, 720], rotation);
        let r = p.timeline.find(id).unwrap();
        p.timeline.tracks[r.track].clips[r.index].effects.freeze = Some(region);
        let clip = p.timeline.clip(id).unwrap();
        let patch = StillPatch::of(&p, clip).unwrap();
        let mut live = vec![LIVE; 1280 * 720 * 4];
        apply_still(&mut live, [1280, 720], &vec![STILL; 1280 * 720 * 4], &patch);
        let pl = placement(&p, clip, 0, Time::from_seconds(1.0)).unwrap();
        let base = base_size(&p, clip).unwrap();
        (live, base, screen_map(pl.full_transform, Pos2::ZERO, 1.0))
    }

    const LIVE: u8 = 10;
    const STILL: u8 = 200;

    /// The decoded pixel (stored orientation) under canvas point `p`.
    fn pixel_at(live: &[u8], map: &Affine2, rotation: i32, p: Pos2) -> u8 {
        let [u, v] = map.invert([p.x, p.y]).unwrap();
        let (x, y) = ct_engine::freeze_region::display_to_stored(rotation, u, v);
        let (x, y) = ((x * 1280.0).floor() as usize, (y * 720.0).floor() as usize);
        live[(y * 1280 + x) * 4]
    }

    #[test]
    fn outlines_follow_the_frozen_pixels() {
        let rounded = |rect: [f32; 4], radius: f32| FreezeRegion {
            rect,
            radius,
            ..FreezeRegion::default()
        };
        let cases = [
            (rounded([0.5, 0.5, 0.4, 0.4], 0.0), 0),
            (rounded([0.5, 0.5, 0.4, 0.4], 100.0), 0),
            (rounded([0.1, 0.2, 0.3, 0.5], 40.0), 0),
            // Wider than the region allows: half its shorter side.
            (rounded([0.5, 0.5, 0.4, 0.4], 1000.0), 0),
            // A phone video stored turned: the radius is measured upright.
            (rounded([0.2, 0.3, 0.6, 0.3], 60.0), 90),
            (rounded([0.2, 0.3, 0.6, 0.3], 60.0), 270),
            (
                FreezeRegion {
                    shape: MaskShape::Ellipse,
                    rect: [0.2, 0.1, 0.5, 0.3],
                    ..FreezeRegion::default()
                },
                0,
            ),
        ];
        for (region, rotation) in cases {
            let (live, base, map) = frozen_pixels(region, rotation);
            let points = outline(&region, base, &map);
            let centre = at(&map, handle_point(region.rect, Grab::Body));
            for p in &points {
                // A few pixels towards the middle is frozen, as far outwards is live.
                let inwards = (centre - *p).normalized() * 3.0;
                let case = format!("{region:?} turned {rotation}: {p:?}");
                assert_eq!(
                    pixel_at(&live, &map, rotation, *p + inwards),
                    STILL,
                    "{case}"
                );
                assert_eq!(
                    pixel_at(&live, &map, rotation, *p - inwards),
                    LIVE,
                    "{case}"
                );
            }
        }
        // A soft edge fades from fully frozen inside to live outside.
        let soft = |shape: MaskShape, radius: f32, feather: f32| FreezeRegion {
            shape,
            rect: [0.2, 0.3, 0.5, 0.4],
            radius,
            feather,
            ..FreezeRegion::default()
        };
        let cases = [
            (soft(MaskShape::Rectangle, 60.0, 40.0), 0),
            (soft(MaskShape::Rectangle, 10.0, 60.0), 0),
            (soft(MaskShape::Rectangle, 0.0, 30.0), 90),
            (soft(MaskShape::Ellipse, 0.0, 40.0), 0),
        ];
        for (region, rotation) in cases {
            let (live, base, map) = frozen_pixels(region, rotation);
            let centre = at(&map, handle_point(region.rect, Grab::Body));
            let reach = region.feather / 2.0;
            for (offset, towards, expected) in [(-reach, 1.0, STILL), (reach, -1.0, LIVE)] {
                let points = contour(&region, base, offset, &map);
                assert!(points.len() > 4, "{region:?}");
                for p in &points {
                    let step = (centre - *p).normalized() * 3.0 * towards;
                    let case = format!("{region:?} turned {rotation}, at {offset}: {p:?}");
                    assert_eq!(
                        pixel_at(&live, &map, rotation, *p + step),
                        expected,
                        "{case}"
                    );
                }
            }
        }
    }

    /// Whether `p` lies inside the closed polyline `points` (crossing number).
    fn inside(points: &[Pos2], p: Pos2) -> bool {
        points.windows(2).fold(false, |inside, s| {
            let (a, b) = (s[0], s[1]);
            if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
                !inside
            } else {
                inside
            }
        })
    }

    /// Distance from `p` to the polyline `points`.
    fn distance(points: &[Pos2], p: Pos2) -> f32 {
        points
            .windows(2)
            .map(|s| {
                let ab = s[1] - s[0];
                let t = ((p - s[0]).dot(ab) / ab.length_sq().max(1e-12)).clamp(0.0, 1.0);
                (s[0] + ab * t).distance(p)
            })
            .fold(f32::MAX, f32::min)
    }

    #[test]
    fn every_pixel_is_on_its_side_of_the_outline() {
        // Between its points too: long, thin ellipses as well as round ones. Canvas
        // points (canvas px at scale 1) away from the outline by more than a decoded
        // pixel's reach (1.5 canvas px per decoded px here) must be frozen inside and
        // live outside; across a soft edge, fully frozen inside its inner line and
        // fully live outside its outer one.
        const MARGIN: f32 = 2.0;
        let ellipse = |rect: [f32; 4], feather: f32| FreezeRegion {
            shape: MaskShape::Ellipse,
            rect,
            feather,
            ..FreezeRegion::default()
        };
        let cases = [
            (ellipse([0.36, 0.37, 0.28, 0.26], 0.0), 0),
            (ellipse([0.2, 0.1, 0.5, 0.3], 0.0), 0),
            (ellipse([0.1, 0.4, 0.8, 0.1], 0.0), 0),
            (ellipse([0.1, 0.4, 0.8, 0.05], 0.0), 0),
            (ellipse([0.0, 0.45, 1.0, 0.03], 0.0), 0),
            (ellipse([0.45, 0.0, 0.03, 1.0], 0.0), 0),
            (ellipse([0.1, 0.4, 0.8, 0.05], 0.0), 90),
            (ellipse([0.1, 0.4, 0.8, 0.1], 24.0), 0),
            (ellipse([0.45, 0.05, 0.05, 0.9], 16.0), 0),
            (
                FreezeRegion {
                    rect: [0.1, 0.4, 0.8, 0.1],
                    radius: 30.0,
                    feather: 12.0,
                    ..FreezeRegion::default()
                },
                0,
            ),
        ];
        for (region, rotation) in cases {
            let (live, base, map) = frozen_pixels(region, rotation);
            let reach = region.feather / 2.0;
            let lines = if region.feather > 0.0 {
                vec![(-reach, true, STILL), (reach, false, LIVE)]
            } else {
                vec![(0.0, true, STILL), (0.0, false, LIVE)]
            };
            for (offset, within, expected) in lines {
                let points = contour(&region, base, offset, &map);
                let (lo, hi) = points.iter().fold(
                    (Pos2::new(f32::MAX, f32::MAX), Pos2::ZERO),
                    |(lo, hi), p| (lo.min(*p), hi.max(*p)),
                );
                let mut wrong = 0;
                let mut worst = 0.0f32;
                for y in (lo.y - 8.0).max(0.0) as i32..(hi.y + 8.0) as i32 {
                    for x in (lo.x - 8.0).max(0.0) as i32..(hi.x + 8.0) as i32 {
                        let p = pos2(x as f32 + 0.5, y as f32 + 0.5);
                        let Some([u, v]) = map.invert([p.x, p.y]) else {
                            continue;
                        };
                        if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
                            continue;
                        }
                        if inside(&points, p) != within
                            || pixel_at(&live, &map, rotation, p) == expected
                        {
                            continue;
                        }
                        let d = distance(&points, p);
                        if d > MARGIN {
                            wrong += 1;
                            worst = worst.max(d);
                        }
                    }
                }
                assert_eq!(
                    wrong,
                    0,
                    "{region:?} turned {rotation}, line at {offset}: pixels up to {worst:.2} px \
                     {} it are not {}",
                    if within { "inside" } else { "outside" },
                    if expected == STILL { "frozen" } else { "live" },
                );
            }
        }
    }

    #[test]
    fn outlines_are_closed() {
        let map = plain();
        let base = [400.0, 200.0];
        let region = FreezeRegion {
            rect: RECT,
            ..FreezeRegion::default()
        };
        let rect = outline(&region, base, &map);
        assert_eq!(rect.len(), 5);
        assert!(near(rect[0], pos2(180.0, 110.0)) && near(rect[2], pos2(340.0, 150.0)));
        assert_eq!(rect[0], rect[4]);
        // Rounded corners: four quarter arcs between the sides.
        let rounded = FreezeRegion {
            radius: 10.0,
            ..region
        };
        let rect = outline(&rounded, base, &map);
        assert_eq!(rect.len(), 4 * (CORNER_SEGMENTS + 1) + 1);
        assert_eq!(rect[0], rect[rect.len() - 1]);
        assert!(
            near(rect[0], pos2(180.0, 120.0)) && near(rect[CORNER_SEGMENTS], pos2(190.0, 110.0))
        );
        let ellipse = outline(
            &FreezeRegion {
                shape: MaskShape::Ellipse,
                ..region
            },
            base,
            &map,
        );
        assert_eq!(ellipse.len(), 65);
        assert_eq!(ellipse[0], ellipse[64]);
        // On the ellipse through the region's side middles, inside its box.
        let centre = pos2(260.0, 130.0);
        for p in &ellipse {
            let (dx, dy) = ((p.x - centre.x) / 80.0, (p.y - centre.y) / 20.0);
            assert!((dx * dx + dy * dy - 1.0).abs() < 1e-3, "{p:?}");
        }
        assert!(near(ellipse[0], pos2(340.0, 130.0)));
        assert!(near(ellipse[16], pos2(260.0, 150.0)));
    }

    #[test]
    fn cursors_show_the_direction() {
        let map = plain();
        assert_eq!(cursor(Grab::Body, &map), CursorIcon::Move);
        assert_eq!(cursor(Grab::Corner(0), &map), CursorIcon::ResizeNwSe);
        assert_eq!(cursor(Grab::Corner(1), &map), CursorIcon::ResizeNeSw);
        assert_eq!(cursor(Grab::Edge(0), &map), CursorIcon::ResizeVertical);
        assert_eq!(cursor(Grab::Edge(3), &map), CursorIcon::ResizeHorizontal);
        // A quarter turn swaps them.
        let turned = screen_map(
            Affine2::rect([300.0, 150.0], [400.0, 200.0], 90.0),
            Pos2::ZERO,
            1.0,
        );
        assert_eq!(cursor(Grab::Body, &turned), CursorIcon::Move);
        assert_eq!(cursor(Grab::Corner(0), &turned), CursorIcon::ResizeNeSw);
        assert_eq!(cursor(Grab::Corner(1), &turned), CursorIcon::ResizeNwSe);
        assert_eq!(cursor(Grab::Edge(0), &turned), CursorIcon::ResizeHorizontal);
        assert_eq!(cursor(Grab::Edge(3), &turned), CursorIcon::ResizeVertical);
    }

    /// Screen axis of a resize cursor in degrees (modulo 180, y down).
    fn cursor_axis(icon: CursorIcon) -> f32 {
        match icon {
            CursorIcon::ResizeHorizontal => 0.0,
            CursorIcon::ResizeNwSe => 45.0,
            CursorIcon::ResizeVertical => 90.0,
            CursorIcon::ResizeNeSw => 135.0,
            other => panic!("not a resize cursor: {other:?}"),
        }
    }

    #[test]
    fn cursors_follow_the_clips_turn() {
        let apart = |a: f32, b: f32| {
            let d = (a - b).rem_euclid(180.0);
            d.min(180.0 - d)
        };
        for turn in [0.0, 30.0, 60.0, 90.0, 120.0, 150.0, 200.0, -100.0] {
            let full = Affine2::rect([960.0, 540.0], [1280.0, 720.0], turn);
            let map = screen_map(full, pos2(40.0, 30.0), 0.5);
            // How a side's handle moves on screen when dragged outwards.
            let side = |i: usize| {
                let outwards = [[0.0, -0.05], [0.05, 0.0], [0.0, 0.05], [-0.05, 0.0]][i];
                let grab = Grab::Edge(i);
                let moved = drag(RECT, grab, outwards, false);
                (at(&map, handle_point(moved, grab)) - at(&map, handle_point(RECT, grab)))
                    .normalized()
            };
            for grab in HANDLES {
                // A corner moves between its two sides.
                let moves = match grab {
                    Grab::Edge(i) => side(i),
                    Grab::Corner(i) => side(i) + side((i + 3) % 4),
                    Grab::Body => unreachable!(),
                };
                let along = moves.y.atan2(moves.x).to_degrees();
                let shown = cursor_axis(cursor(grab, &map));
                assert!(
                    apart(shown, along) < 22.6,
                    "turn {turn}, {grab:?}: moves along {along}°, cursor at {shown}°"
                );
            }
        }
    }

    fn project_with_video(size: [u32; 2], rotation: i32) -> (Project, ct_model::ClipId) {
        let mut p = Project::default();
        p.media.push(MediaItem {
            id: MediaId(1),
            path: "v.mp4".into(),
            name: "v.mp4".into(),
            info: MediaInfo {
                duration: Time::from_seconds(10.0),
                container: "mp4".into(),
                video: vec![VideoStreamInfo {
                    index: 0,
                    width: size[0],
                    height: size[1],
                    frame_rate: None,
                    codec: "h264".into(),
                    pixel_format: "yuv420p".into(),
                    rotation,
                    bit_rate: None,
                    title: None,
                }],
                audio: vec![],
                file_size: 0,
                is_still_image: false,
            },
            cursor: None,
            provenance: None,
        });
        let clip = Clip::new(
            Time::ZERO,
            Time::from_seconds(5.0),
            ClipSource::Media {
                media: MediaId(1),
                video_stream: Some(0),
                audio_stream: None,
            },
            Time::ZERO,
            Some(Time::from_seconds(10.0)),
        );
        let id = p.timeline.insert_clip(0, clip).unwrap();
        (p, id)
    }

    #[test]
    fn handles_follow_scaled_rotated_cropped_and_turned_clips() {
        let origin = pos2(40.0, 30.0);
        let scale = 0.5;
        let t = Time::from_seconds(1.0);
        let cases: [(i32, f32, f32, [f32; 4]); 4] = [
            (0, 1.0, 0.0, [0.0; 4]),
            (0, 0.5, 30.0, [0.1, 0.2, 0.05, 0.0]),
            (90, 0.7, -15.0, [0.0, 0.1, 0.2, 0.0]),
            (270, 1.2, 90.0, [0.3, 0.0, 0.0, 0.25]),
        ];
        for (rotation, size, turn, crop) in cases {
            let (mut p, id) = project_with_video([1280, 720], rotation);
            let r = p.timeline.find(id).unwrap();
            let clip = &mut p.timeline.tracks[r.track].clips[r.index];
            clip.transform.scale.value = size;
            clip.transform.rotation.value = turn;
            clip.transform.position.value = [120.0, -60.0];
            let uncropped = placement(&p, p.timeline.clip(id).unwrap(), 0, t).unwrap();
            let r = p.timeline.find(id).unwrap();
            p.timeline.tracks[r.track].clips[r.index].transform.crop =
                ct_model::Animatable::constant(crop);
            let pl = placement(&p, p.timeline.clip(id).unwrap(), 0, t).unwrap();
            // The region lies on the picture, not on its visible (cropped) part.
            assert_eq!(pl.full_transform, uncropped.full_transform);
            let map = screen_map(pl.full_transform, origin, scale);
            for grab in HANDLES {
                let [u, v] = handle_point(RECT, grab);
                let [x, y] = pl.full_transform.apply(u, v);
                let expected = origin + vec2(x, y) * scale;
                assert!(near(at(&map, [u, v]), expected), "{rotation} {grab:?}");
                assert_eq!(hit(RECT, &map, expected, REACH), Some(grab), "{rotation}");
            }
            // A dragged corner lands under the pointer, whatever the clip's turn.
            let pointer = at(&map, handle_point(RECT, Grab::Corner(2))) + vec2(7.0, -5.0);
            let picked = map.invert([pointer.x, pointer.y]).unwrap();
            let [u, v] = handle_point(RECT, Grab::Corner(2));
            let moved = drag(RECT, Grab::Corner(2), [picked[0] - u, picked[1] - v], false);
            assert!(
                at(&map, handle_point(moved, Grab::Corner(2))).distance(pointer) < 0.05,
                "rotation {rotation}, turn {turn}"
            );
        }
        // A phone video stored turned: the region's corners are those of the upright
        // picture (720 × 1280 fitted into 1920 × 1080: 607.5 × 1080, centred).
        let (p, id) = project_with_video([1280, 720], 90);
        let pl = placement(&p, p.timeline.clip(id).unwrap(), 0, t).unwrap();
        let map = screen_map(pl.full_transform, Pos2::ZERO, 1.0);
        let whole = [0.0, 0.0, 1.0, 1.0];
        assert!(near(
            at(&map, handle_point(whole, Grab::Corner(0))),
            pos2(656.25, 0.0)
        ));
        assert!(near(
            at(&map, handle_point(whole, Grab::Corner(2))),
            pos2(1263.75, 1080.0)
        ));
    }
}
