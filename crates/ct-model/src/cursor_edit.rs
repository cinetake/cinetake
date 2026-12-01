//! Non-destructive cursor appearance and movement edits in recorded source time.

use crate::Time;
use crate::cursor::{CursorSample, CursorTrack};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const MAX_POINTS: usize = 10_000;
pub const MAX_RANGES: usize = 1_000;
const MAX_SECONDS: f64 = 7.0 * 24.0 * 3600.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BuiltInCursor {
    Arrow,
    Ring,
    Crosshair,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CursorReplacement {
    BuiltIn(BuiltInCursor),
    /// Hotspot as fractions of the decoded image; independent of its resolution.
    Custom {
        path: PathBuf,
        hotspot: [f32; 2],
    },
}

impl CursorReplacement {
    pub fn validate(&self) -> Result<(), &'static str> {
        if let Self::Custom { path, hotspot } = self
            && (path.as_os_str().is_empty() || !position_valid(*hotspot))
        {
            return Err("invalid custom cursor path or hotspot");
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CursorPointEdit {
    pub time: Time,
    /// None removes this position control point; shape/visibility events survive.
    pub position: Option<[f32; 2]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CursorInterval {
    pub start: Time,
    pub end: Time,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CursorPathEdits {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<CursorPointEdit>,
    /// Original position samples strictly inside these ranges are erased. Explicit
    /// moved points win, so a later point move can bend a straightened segment.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub erased: Vec<CursorInterval>,
}

fn position_valid(p: [f32; 2]) -> bool {
    p.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v))
}
fn time_valid(t: Time) -> bool {
    t >= Time::ZERO && t <= Time::from_seconds(MAX_SECONDS)
}

impl CursorPathEdits {
    pub fn is_empty(&self) -> bool {
        self.points.is_empty() && self.erased.is_empty()
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        if self.points.len() > MAX_POINTS || self.erased.len() > MAX_RANGES {
            return Err("too many cursor edits");
        }
        if self.points.windows(2).any(|w| w[0].time >= w[1].time)
            || self
                .points
                .iter()
                .any(|p| !time_valid(p.time) || p.position.is_some_and(|p| !position_valid(p)))
            || self
                .erased
                .iter()
                .any(|r| !time_valid(r.start) || !time_valid(r.end) || r.start >= r.end)
        {
            return Err("invalid cursor edit coordinates or times");
        }
        Ok(())
    }

    pub fn set_point(
        &mut self,
        time: Time,
        position: Option<[f32; 2]>,
    ) -> Result<(), &'static str> {
        if !time_valid(time) || position.is_some_and(|p| !position_valid(p)) {
            return Err("invalid cursor point");
        }
        match self.points.binary_search_by_key(&time, |p| p.time) {
            Ok(i) => self.points[i].position = position,
            Err(i) => {
                if self.points.len() >= MAX_POINTS {
                    return Err("too many cursor edits");
                }
                self.points.insert(i, CursorPointEdit { time, position });
            }
        }
        Ok(())
    }

    pub fn straighten(
        &mut self,
        original: &CursorTrack,
        start: Time,
        end: Time,
    ) -> Result<(), &'static str> {
        if !time_valid(start) || !time_valid(end) || start >= end {
            return Err("invalid cursor interval");
        }
        let edited = self.apply(original);
        let a = edited.at(start).ok_or("empty cursor path")?;
        let b = edited.at(end).ok_or("empty cursor path")?;
        let [w, h] = original.size.map(|v| v.max(1) as f32);
        let mut next = self.clone();
        next.points.retain(|p| p.time <= start || p.time >= end);
        next.set_point(
            start,
            Some([(a.x / w).clamp(0.0, 1.0), (a.y / h).clamp(0.0, 1.0)]),
        )?;
        next.set_point(
            end,
            Some([(b.x / w).clamp(0.0, 1.0), (b.y / h).clamp(0.0, 1.0)]),
        )?;
        next.erased.push(CursorInterval { start, end });
        next.erased.sort_by_key(|r| r.start);
        let mut ranges: Vec<CursorInterval> = Vec::new();
        for range in next.erased {
            if let Some(last) = ranges.last_mut()
                && range.start <= last.end
            {
                last.end = last.end.max(range.end);
            } else {
                ranges.push(range);
            }
        }
        next.erased = ranges;
        next.validate()?;
        *self = next;
        Ok(())
    }

    /// Position control points for the editor. Source shape and visibility events
    /// are retained separately by `apply`, including at deleted position points.
    pub fn control_points(&self, original: &CursorTrack) -> Vec<CursorSample> {
        let mut points = original
            .samples
            .iter()
            .copied()
            .filter(|s| {
                !self.erased.iter().any(|r| r.start < s.t && s.t < r.end)
                    && self.points.binary_search_by_key(&s.t, |p| p.time).is_err()
            })
            .collect::<Vec<_>>();
        for edit in &self.points {
            if let Some(position) = edit.position
                && let Some(mut sample) = original.at(edit.time)
            {
                sample.t = edit.time;
                [sample.x, sample.y] = [
                    position[0] * original.size[0] as f32,
                    position[1] * original.size[1] as f32,
                ];
                points.push(sample);
            }
        }
        points.sort_by_key(|p| p.t);
        points.dedup_by_key(|p| p.t);
        points
    }

    pub fn apply(&self, original: &CursorTrack) -> CursorTrack {
        if self.is_empty() {
            return original.clone();
        }
        let controls = CursorTrack {
            samples: self.control_points(original),
            ..Default::default()
        };
        let mut edited = original.clone();
        if controls.samples.is_empty() {
            edited.samples.clear();
            return edited;
        }
        for sample in &mut edited.samples {
            if let Some(position) = controls.at(sample.t) {
                [sample.x, sample.y] = [position.x, position.y];
            }
        }
        for point in &self.points {
            if let Some(position) = point.position
                && let Some(mut sample) = original.at(point.time)
            {
                sample.t = point.time;
                [sample.x, sample.y] = [
                    position[0] * original.size[0] as f32,
                    position[1] * original.size[1] as f32,
                ];
                if let Err(i) = edited.samples.binary_search_by_key(&point.time, |s| s.t) {
                    edited.samples.insert(i, sample);
                }
            }
        }
        for click in &mut edited.clicks {
            if let (Some(before), Some(after)) = (original.at(click.t), controls.at(click.t)) {
                click.x += after.x - before.x;
                click.y += after.y - before.y;
            }
        }
        edited
    }
}
