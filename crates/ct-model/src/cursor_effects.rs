//! How the recorded cursor is drawn on a clip: size, visibility, smoothing,
//! highlight, spotlight, magnifier and click rings.

use serde::{Deserialize, Serialize};

use crate::annotation::Rgba;
use crate::cursor::{Click, CursorSample, CursorTrack, MouseButton};
use crate::time::Time;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CursorHighlight {
    pub color: Rgba,
    /// Radius in recorded pixels.
    pub radius: f32,
}

impl Default for CursorHighlight {
    fn default() -> Self {
        Self {
            color: [255, 220, 40, 255],
            radius: 36.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CursorSpotlight {
    pub radius: f32,
    /// How much the rest of the clip is darkened (0..=1).
    pub dim: f32,
}

impl Default for CursorSpotlight {
    fn default() -> Self {
        Self {
            radius: 120.0,
            dim: 0.55,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CursorMagnify {
    pub radius: f32,
    pub zoom: f32,
}

impl Default for CursorMagnify {
    fn default() -> Self {
        Self {
            radius: 110.0,
            zoom: 2.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ClickRings {
    #[serde(default, skip_serializing_if = "ClickStyle::is_rings")]
    pub style: ClickStyle,
    pub left: Rgba,
    pub right: Rgba,
    /// Largest ring radius in recorded pixels.
    pub radius: f32,
    /// Seconds a ring is visible.
    pub duration: f32,
}

impl Default for ClickRings {
    fn default() -> Self {
        Self {
            style: ClickStyle::Rings,
            left: [255, 255, 255, 230],
            right: [255, 120, 60, 230],
            radius: 34.0,
            duration: 0.45,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClickStyle {
    #[default]
    Rings,
    Target,
}

impl ClickStyle {
    pub fn is_rings(&self) -> bool {
        *self == Self::Rings
    }
}

/// Generated feedback, independent of the recording's audio streams and pitch.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ClickSound {
    /// Linear gain, multiplied by clip envelopes and the enclosing track gains.
    pub volume: f32,
}

impl Default for ClickSound {
    fn default() -> Self {
        Self { volume: 0.5 }
    }
}

impl ClickRings {
    pub fn color(&self, button: MouseButton) -> Rgba {
        match button {
            MouseButton::Right => self.right,
            _ => self.left,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CursorEffects {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replacement: Option<crate::cursor_edit::CursorReplacement>,
    #[serde(skip_serializing_if = "crate::cursor_edit::CursorPathEdits::is_empty")]
    pub path: crate::cursor_edit::CursorPathEdits,
    pub hidden: bool,
    /// Multiplies the recorded cursor size.
    pub scale: f32,
    /// 0 = raw movement, 1 = strongly smoothed.
    pub smoothing: f32,
    pub highlight: Option<CursorHighlight>,
    pub spotlight: Option<CursorSpotlight>,
    pub magnify: Option<CursorMagnify>,
    pub clicks: Option<ClickRings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub click_sound: Option<ClickSound>,
}

impl Default for CursorEffects {
    fn default() -> Self {
        Self {
            replacement: None,
            path: Default::default(),
            hidden: false,
            scale: 1.0,
            smoothing: 0.0,
            highlight: None,
            spotlight: None,
            magnify: None,
            clicks: None,
            click_sound: None,
        }
    }
}

impl CursorEffects {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn validate_click_sound(&self) -> Result<(), String> {
        if self
            .click_sound
            .is_some_and(|sound| !sound.volume.is_finite() || !(0.0..=2.0).contains(&sound.volume))
        {
            return Err("click sound volume must be finite and between 0 and 2".into());
        }
        Ok(())
    }
}

/// Longest smoothing window (standard deviation) at `smoothing = 1`.
const MAX_SIGMA_SECONDS: f64 = 0.18;
/// Positions averaged on each side of a smoothed sample (over ±2.5 σ).
const SMOOTHING_TAPS: i32 = 16;

impl CursorTrack {
    /// Cursor state at `t` with the movement averaged over a window that grows with
    /// `smoothing` (0..=1). Shape and visibility are those at `t`.
    pub fn smoothed_at(&self, t: Time, smoothing: f32) -> Option<CursorSample> {
        let raw = self.at(t)?;
        if smoothing <= 0.0 {
            return Some(raw);
        }
        let sigma = MAX_SIGMA_SECONDS * smoothing.clamp(0.0, 1.0) as f64;
        let step = 2.5 * sigma / SMOOTHING_TAPS as f64;
        let (mut x, mut y, mut weights) = (0.0f64, 0.0f64, 0.0f64);
        for i in -SMOOTHING_TAPS..=SMOOTHING_TAPS {
            let dt = i as f64 * step;
            let Some(s) = self.at(t + Time::from_seconds(dt)) else {
                continue;
            };
            let w = (-(dt * dt) / (2.0 * sigma * sigma)).exp();
            x += s.x as f64 * w;
            y += s.y as f64 * w;
            weights += w;
        }
        Some(CursorSample {
            x: (x / weights) as f32,
            y: (y / weights) as f32,
            ..raw
        })
    }

    /// Button presses whose ring is visible at `t`, with their progress (0..1).
    pub fn active_clicks(&self, t: Time, duration: f32) -> impl Iterator<Item = (&Click, f32)> {
        // Whole milliseconds: f32 seconds are not exact.
        let duration = Time::from_millis((duration.max(0.01) * 1000.0).round() as i64);
        let first = self.clicks.partition_point(|c| c.t + duration <= t);
        self.clicks[first..]
            .iter()
            .take_while(move |c| c.t <= t)
            .filter(|c| c.down)
            .map(move |c| {
                let p = (t - c.t).as_seconds() / duration.as_seconds();
                (c, p as f32)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track() -> CursorTrack {
        let mut track = CursorTrack {
            size: [100, 100],
            ..Default::default()
        };
        // Zig-zag: x alternates every 10 ms, y moves steadily.
        for i in 0..200 {
            track.samples.push(CursorSample {
                t: Time::from_millis(i * 10),
                x: if i % 2 == 0 { 40.0 } else { 60.0 },
                y: i as f32,
                image: 1,
                visible: true,
            });
        }
        for (ms, down) in [(500, true), (550, false), (900, true)] {
            track.clicks.push(Click {
                t: Time::from_millis(ms),
                x: 1.0,
                y: 2.0,
                button: MouseButton::Left,
                down,
            });
        }
        track
    }

    #[test]
    fn smoothing_removes_jitter_but_keeps_the_path() {
        let track = track();
        let t = Time::from_millis(1000);
        let raw = track.smoothed_at(t, 0.0).unwrap();
        assert_eq!(raw.x, 40.0);
        let smooth = track.smoothed_at(t, 1.0).unwrap();
        assert!(
            (smooth.x - 50.0).abs() < 2.0,
            "jitter averaged out: {}",
            smooth.x
        );
        assert!(
            (smooth.y - 100.0).abs() < 1.0,
            "steady movement kept: {}",
            smooth.y
        );
    }

    #[test]
    fn click_rings_live_for_their_duration() {
        let track = track();
        let at = |ms| -> Vec<f32> {
            track
                .active_clicks(Time::from_millis(ms), 0.2)
                .map(|(_, p)| p)
                .collect()
        };
        assert!(at(499).is_empty());
        assert_eq!(at(600), vec![0.5], "releases are not shown");
        assert!(at(700).is_empty());
        assert_eq!(at(950), vec![0.25]);
    }

    #[test]
    fn defaults_are_not_serialized_into_clips() {
        assert!(CursorEffects::default().is_default());
        let effects: CursorEffects = serde_json::from_str("{\"scale\": 2.0}").unwrap();
        assert_eq!(effects.scale, 2.0);
        assert!(!effects.hidden);
    }
}
