//! Alignment against visible bounds in the current local canvas.
use crate::app::EditorApp;
use ct_model::{ClipId, Time};
use egui::{Rect, Vec2, vec2};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SnapResult {
    pub delta: Vec2,
    pub guides: [Option<f32>; 2],
}

pub fn snap_move(bounds: Rect, delta: Vec2, targets: &[Rect], tolerance: f32) -> SnapResult {
    let moved = bounds.translate(delta);
    let mut result = SnapResult {
        delta,
        guides: [None; 2],
    };
    for axis in 0..2 {
        let points = [moved.min[axis], moved.center()[axis], moved.max[axis]];
        let mut best = f32::INFINITY;
        for target in targets {
            for to in [target.center()[axis], target.min[axis], target.max[axis]] {
                for from in points {
                    let distance = to - from;
                    if distance.abs() <= tolerance && distance.abs() < best {
                        best = distance.abs();
                        result.delta[axis] = delta[axis] + distance;
                        result.guides[axis] = Some(to);
                    }
                }
            }
        }
    }
    result
}

pub(super) fn bounds(app: &EditorApp, id: ClipId, time: Time) -> Option<Rect> {
    let clip = app.project().timeline.clip(id)?;
    let track = app.project().timeline.find(id)?.track;
    let placement = ct_engine::composition::placement(app.project(), clip, track, time)?;
    let transform = ct_engine::composition::frame_rect(app.project(), &placement)
        .unwrap_or(placement.transform);
    let warp = clip.transform.corner_pin.as_ref().and_then(|pin| {
        ct_engine::composition::corner_warp(placement.full_transform, pin.at(time - clip.start))
    });
    let points = transform.corners().map(|point| {
        let point = warp.and_then(|warp| warp.apply(point)).unwrap_or(point);
        let point = ct_engine::camera::for_track(app.project(), track, time).apply(point);
        egui::pos2(point[0], point[1])
    });
    Some(Rect::from_points(&points))
}

pub(super) fn targets(app: &EditorApp, exclude: ClipId, time: Time) -> Vec<Rect> {
    let size = app.canvas_size();
    let canvas = Rect::from_min_size(egui::Pos2::ZERO, vec2(size[0] as f32, size[1] as f32));
    let mut targets = vec![canvas];
    targets.extend(
        ct_engine::composition::placements(app.project(), time)
            .iter()
            .filter(|p| p.clip != exclude && p.opacity > 0.0)
            .filter_map(|p| bounds(app, p.clip, time)),
    );
    targets
}
