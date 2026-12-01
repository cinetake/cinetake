//! Cropping uses the uncropped picture's display orientation, before decoration.
use super::view::View;
use ct_render::{Affine2, Projective2};
use egui::Pos2;

pub const MIN_VISIBLE: f32 = ct_model::animation::crop::MIN_VISIBLE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grab {
    Corner(usize),
    Edge(usize),
}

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

pub fn maximum(crop: [f32; 4], edge: usize) -> f32 {
    (1.0 - crop[(edge + 2) % 4] - MIN_VISIBLE).clamp(0.0, 0.95)
}

pub fn drag(base: [f32; 4], grab: Grab, delta: [f32; 2]) -> [f32; 4] {
    let mut crop = base;
    let sides: &[usize] = match grab {
        Grab::Corner(0) => &[0, 1],
        Grab::Corner(1) => &[2, 1],
        Grab::Corner(2) => &[2, 3],
        Grab::Corner(_) => &[0, 3],
        Grab::Edge(0) => &[1],
        Grab::Edge(1) => &[2],
        Grab::Edge(2) => &[3],
        Grab::Edge(_) => &[0],
    };
    for &edge in sides {
        let sign = if edge < 2 { 1.0 } else { -1.0 };
        crop[edge] = (base[edge] + sign * delta[edge % 2]).clamp(0.0, maximum(base, edge));
    }
    crop
}

pub fn point(crop: [f32; 4], grab: Grab) -> [f32; 2] {
    let [left, top, right, bottom] = crop;
    let (right, bottom) = (1.0 - right, 1.0 - bottom);
    let (x, y) = ((left + right) / 2.0, (top + bottom) / 2.0);
    match grab {
        Grab::Corner(0) => [left, top],
        Grab::Corner(1) => [right, top],
        Grab::Corner(2) => [right, bottom],
        Grab::Corner(_) => [left, bottom],
        Grab::Edge(0) => [x, top],
        Grab::Edge(1) => [right, y],
        Grab::Edge(2) => [x, bottom],
        Grab::Edge(_) => [left, y],
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Mapping {
    pub full: Affine2,
    pub warp: Option<Projective2>,
    pub view: View,
    pub camera: ct_engine::camera::CameraMap,
}
impl Mapping {
    pub fn screen(self, point: [f32; 2]) -> Option<Pos2> {
        let point = self.full.apply(point[0], point[1]);
        let point = match self.warp {
            Some(warp) => warp.apply(point)?,
            None => point,
        };
        Some(self.view.to_screen(self.camera.apply(point)))
    }
    pub fn picture(self, point: Pos2) -> Option<[f32; 2]> {
        let point = self.camera.invert(self.view.to_canvas(point));
        let point = match self.warp {
            Some(warp) => warp.inverse()?.apply(point)?,
            None => point,
        };
        self.full.invert(point)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CropDrag {
    pub clip: ct_model::ClipId,
    pub mapping: Mapping,
    pub base: [f32; 4],
    /// The playhead at gesture start; later pointer frames update this one key.
    pub local: ct_model::Time,
    pub grab: Grab,
    pub start: [f32; 2],
}
