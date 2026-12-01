//! One in-progress gesture. Subpixel duplicate samples are discarded; turns remain.
use super::*;
use ct_model::annotation::MAX_FREEHAND_POINTS;
use ct_model::recording_drawing::RecordedPoint;

pub(super) struct Draft {
    pub drawing: Drawing,
    started: Instant,
}
impl Draft {
    pub fn new(mut drawing: Drawing, at: Instant) -> Self {
        if drawing.tool == DrawingTool::Pen {
            drawing.points.push(RecordedPoint {
                position: drawing.from,
                elapsed: Time::ZERO,
            });
        }
        Self {
            drawing,
            started: at,
        }
    }
    pub fn update(&mut self, position: [f32; 2], at: Instant, released: bool) -> Result<(), ()> {
        if self.drawing.tool != DrawingTool::Pen {
            self.drawing.to = position;
            return Ok(());
        }
        let last = self.drawing.points.last().unwrap();
        let elapsed = Time::from_seconds(at.saturating_duration_since(self.started).as_secs_f64())
            .max(last.elapsed);
        let distance = (position[0] - last.position[0]).hypot(position[1] - last.position[1]);
        if (!released && distance < 0.75) || (position == last.position && elapsed == last.elapsed)
        {
            return Ok(());
        }
        if self.drawing.points.len() >= MAX_FREEHAND_POINTS {
            return Err(());
        }
        self.drawing
            .points
            .push(RecordedPoint { position, elapsed });
        self.drawing.to = position;
        Ok(())
    }
}
