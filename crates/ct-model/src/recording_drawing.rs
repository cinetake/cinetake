//! Editable live drawings, stored on the recorder's source clock in its input log.
//! Imported drawings become ordinary annotation clips; playback never depends on
//! this log after placement.
use crate::Time;
use crate::annotation::{Annotation, AnnotationKind, EffectKind, ShapeKind, Stroke};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{self, BufRead, Read};
use std::path::Path;

mod freehand;
pub use freehand::RecordedPoint;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DrawingTool {
    Pen,
    Arrow,
    Rectangle,
    Highlight,
    Pixelate,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Drawing {
    pub tool: DrawingTool,
    /// Endpoints in recorded-area pixels, independent of desktop position or DPI.
    pub from: [f32; 2],
    pub to: [f32; 2],
    pub color: [u8; 4],
    pub width: f32,
    pub amount: f32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<RecordedPoint>,
}

impl Drawing {
    pub fn valid(&self, size: [u32; 2]) -> bool {
        size.iter().all(|v| (1..=16384).contains(v))
            && self.from.iter().chain(&self.to).all(|v| v.is_finite())
            && (0..2).all(|i| {
                self.from[i] >= 0.0
                    && self.to[i] >= 0.0
                    && self.from[i] <= size[i] as f32
                    && self.to[i] <= size[i] as f32
            })
            && self.width.is_finite()
            && (1.0..=64.0).contains(&self.width)
            && self.amount.is_finite()
            && (self.tool == DrawingTool::Pen || self.points.is_empty())
            && match self.tool {
                DrawingTool::Pixelate => (2.0..=200.0).contains(&self.amount),
                DrawingTool::Highlight => (0.0..=1.0).contains(&self.amount),
                _ => true,
            }
            && match self.tool {
                DrawingTool::Pen => self.valid_pen(size),
                DrawingTool::Arrow => {
                    (self.to[0] - self.from[0]).hypot(self.to[1] - self.from[1]) >= 2.0
                }
                _ => (0..2).all(|i| (self.to[i] - self.from[i]).abs() >= 2.0),
            }
    }

    /// Native editable annotation, its centre in source pixels and clockwise angle.
    pub fn annotation(&self) -> (Annotation, [f32; 2], f32) {
        if self.tool == DrawingTool::Pen {
            return self.pen_annotation();
        }
        let dx = self.to[0] - self.from[0];
        let dy = self.to[1] - self.from[1];
        let center = [
            (self.from[0] + self.to[0]) * 0.5,
            (self.from[1] + self.to[1]) * 0.5,
        ];
        let mut annotation = match self.tool {
            DrawingTool::Pen => unreachable!("handled above"),
            DrawingTool::Arrow => Annotation::arrow(self.color),
            DrawingTool::Rectangle => {
                let mut a = Annotation::shape(ShapeKind::Rectangle, self.color);
                a.style.fill = None;
                a.style.shadow = None;
                a.style.stroke = Some(Stroke {
                    color: self.color,
                    width: self.width,
                    dashed: false,
                });
                a
            }
            DrawingTool::Highlight => Annotation::effect(EffectKind::Highlight),
            DrawingTool::Pixelate => Annotation::effect(EffectKind::Pixelate),
        };
        annotation.size = [dx.abs().max(1.0), dy.abs().max(1.0)];
        if let Some(stroke) = &mut annotation.style.stroke {
            stroke.width = self.width;
        }
        if let AnnotationKind::Effect(effect) = &mut annotation.kind {
            effect.amount = self.amount;
            if self.tool == DrawingTool::Highlight {
                annotation.style.fill = Some(self.color);
            }
        }
        let rotation = if self.tool == DrawingTool::Arrow {
            annotation.size = [dx.hypot(dy), (self.width * 5.0).max(12.0)];
            dy.atan2(dx).to_degrees()
        } else {
            0.0
        };
        (annotation, center, rotation)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "lowercase")]
pub enum DrawingEvent {
    Add {
        id: u64,
        drawing: Drawing,
    },
    /// End this object's visible interval, preserving what was shown earlier.
    Hide {
        id: u64,
    },
    /// End all currently visible intervals.
    Clear,
    /// Undo an object, including its earlier appearance in the take.
    Remove {
        id: u64,
    },
}

impl DrawingEvent {
    pub fn valid(&self, size: [u32; 2]) -> bool {
        match self {
            Self::Add { id, drawing } => *id != 0 && drawing.valid(size),
            Self::Hide { id } | Self::Remove { id } => *id != 0,
            Self::Clear => true,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TimedDrawing {
    pub start: Time,
    /// None means visible to the end of the recording, including recovered takes.
    pub end: Option<Time>,
    pub drawing: Drawing,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RecordingDrawings {
    pub size: [u32; 2],
    pub items: Vec<TimedDrawing>,
}

// Ignores cursor images without decoding or retaining their base64 content.
#[derive(Deserialize)]
struct Line {
    kind: String,
    #[serde(default)]
    version: u32,
    #[serde(default)]
    width: u32,
    #[serde(default)]
    height: u32,
    #[serde(default)]
    t: Option<Time>,
    #[serde(default)]
    event: Option<DrawingEvent>,
}

impl RecordingDrawings {
    pub fn load(path: &Path) -> io::Result<Self> {
        Self::read(io::BufReader::new(std::fs::File::open(path)?))
    }

    pub fn read(mut input: impl BufRead) -> io::Result<Self> {
        const MAX_LINE: u64 = 16 * 1024 * 1024;
        let mut result = Self::default();
        let mut by_id = HashMap::<u64, usize>::new();
        let mut active = HashMap::<u64, usize>::new();
        let mut items = Vec::<Option<TimedDrawing>>::new();
        let mut bytes = Vec::new();
        loop {
            bytes.clear();
            let count = input
                .by_ref()
                .take(MAX_LINE + 1)
                .read_until(b'\n', &mut bytes)?;
            if count == 0 {
                break;
            }
            if count as u64 > MAX_LINE {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "recording log line is too large",
                ));
            }
            // A crash may leave half of the last event; it never becomes a drawing.
            if bytes.last() != Some(&b'\n') {
                break;
            }
            let Ok(line) = serde_json::from_slice::<Line>(&bytes) else {
                continue;
            };
            if line.kind == "header"
                && result.size == [0, 0]
                && line.version == 1
                && [line.width, line.height]
                    .iter()
                    .all(|v| (1..=16384).contains(v))
            {
                result.size = [line.width, line.height];
            }
            if line.kind != "drawing" || result.size == [0, 0] {
                continue;
            }
            let Some(time) = line.t.filter(|t| *t >= Time::ZERO) else {
                continue;
            };
            let Some(event) = line.event.filter(|event| event.valid(result.size)) else {
                continue;
            };
            match event {
                DrawingEvent::Add { id, drawing } => {
                    if by_id.contains_key(&id) || drawing.duration() > time {
                        continue;
                    }
                    let index = items.len();
                    items.push(Some(TimedDrawing {
                        start: time - drawing.duration(),
                        end: None,
                        drawing,
                    }));
                    by_id.insert(id, index);
                    active.insert(id, index);
                }
                DrawingEvent::Hide { id } => {
                    if let Some(&index) = active.get(&id)
                        && let Some(item) = &mut items[index]
                        && time >= item.start
                    {
                        item.end = Some(time);
                        active.remove(&id);
                    }
                }
                DrawingEvent::Clear => {
                    active.retain(|_, index| {
                        if let Some(item) = &mut items[*index]
                            && time >= item.start
                        {
                            item.end = Some(time);
                            false
                        } else {
                            true
                        }
                    });
                }
                DrawingEvent::Remove { id } => {
                    if let Some(&index) = by_id.get(&id) {
                        items[index] = None;
                        active.remove(&id);
                    }
                }
            }
        }
        result.items = items.into_iter().flatten().collect();
        Ok(result)
    }
}
