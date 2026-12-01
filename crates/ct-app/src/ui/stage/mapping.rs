//! The saved camera and the unsaved workspace view have separate coordinate owners.
use super::view::View;
use ct_engine::camera::CameraMap;
use ct_model::{Project, Time};
use egui::{Pos2, Vec2, vec2};

#[derive(Clone, Copy, Debug)]
pub struct StageMap {
    pub workspace: View,
    pub camera: CameraMap,
}

impl StageMap {
    pub fn for_track(project: &Project, track: usize, time: Time, workspace: View) -> Self {
        Self {
            workspace,
            camera: ct_engine::camera::for_track(project, track, time),
        }
    }
    pub fn to_screen(self, point: [f32; 2]) -> Pos2 {
        self.workspace.to_screen(self.camera.apply(point))
    }
    pub fn to_content(self, point: Pos2) -> [f32; 2] {
        self.camera.invert(self.workspace.to_canvas(point))
    }
    pub fn content_delta(self, delta: Vec2) -> Vec2 {
        delta / (self.workspace.scale * self.camera.scale)
    }
    pub fn display_delta(self, delta: [f32; 2]) -> Vec2 {
        vec2(delta[0], delta[1]) * self.workspace.scale * self.camera.scale
    }
}
