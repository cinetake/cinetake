//! Read-only captured-frame access and durable drawing commands for the UI.
use super::Recorder;
use crate::win::GrabbedFrame;
use ct_model::Time;
use ct_model::recording_drawing::DrawingEvent;
use std::sync::atomic::Ordering;
use std::time::Instant;

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct DrawingGeometry {
    pub origin: [i32; 2],
    pub size: [u32; 2],
    pub window: Option<usize>,
}
pub struct DrawingFrame {
    pub origin: [i32; 2],
    pub size: [u32; 2],
    pub recorded_size: [u32; 2],
    pub frame: GrabbedFrame,
}
impl Recorder {
    pub fn record_drawing_at(
        &self,
        at: Instant,
        event: DrawingEvent,
    ) -> std::io::Result<Option<Time>> {
        if self.stop.load(Ordering::Relaxed) || self.has_failed() {
            return Err(std::io::Error::other("the recording has stopped"));
        }
        if !event.valid(self.drawing_geometry.size) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "invalid recording drawing",
            ));
        }
        self.markers
            .as_ref()
            .ok_or_else(|| std::io::Error::other("the recording log is unavailable"))?
            .drawing_at(event, at)
    }
    pub fn drawing_frame(&self) -> Option<DrawingFrame> {
        let geometry = self.drawing_geometry;
        let frame = self.grabber.latest.lock().ok()?.clone()?;
        let (origin, available) = if let Some(window) = geometry.window {
            crate::win::window_target::check(window).ok()?;
            crate::win::window_rect(window)?
        } else {
            (geometry.origin, geometry.size)
        };
        let size = [
            geometry.size[0].min(available[0]).min(frame.width),
            geometry.size[1].min(available[1]).min(frame.height),
        ];
        (!size.contains(&0)).then_some(DrawingFrame {
            origin,
            size,
            recorded_size: geometry.size,
            frame,
        })
    }
}
