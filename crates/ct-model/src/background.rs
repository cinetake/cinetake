//! Procedural backgrounds: gradients and moving patterns that the compositor draws
//! over the whole canvas.

use serde::{Deserialize, Serialize};

use crate::annotation::Rgba;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BackgroundKind {
    /// Linear gradient through the colors, slowly turning when animated.
    #[default]
    Gradient,
    /// Radial gradient from the centre outwards, slowly pulsing when animated.
    Radial,
    /// Soft color clouds drifting over each other.
    Flow,
    /// Layered waves.
    Waves,
    /// Diagonal stripes.
    Stripes,
    /// Blurred floating circles.
    Bokeh,
}

impl BackgroundKind {
    pub const ALL: [BackgroundKind; 6] = [
        BackgroundKind::Gradient,
        BackgroundKind::Radial,
        BackgroundKind::Flow,
        BackgroundKind::Waves,
        BackgroundKind::Stripes,
        BackgroundKind::Bokeh,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Background {
    pub kind: BackgroundKind,
    /// Three colors (straight RGBA); patterns blend between them.
    pub colors: [Rgba; 3],
    /// Animation speed: 0 = still, 1 = normal.
    pub speed: f32,
    /// Pattern size: 1 = normal.
    pub scale: f32,
    /// Direction of gradients, waves and stripes in degrees (clockwise from the x axis).
    pub angle: f32,
}

impl Default for Background {
    fn default() -> Self {
        Self {
            kind: BackgroundKind::Gradient,
            colors: [
                [38, 52, 120, 255],
                [112, 64, 160, 255],
                [232, 110, 120, 255],
            ],
            speed: 1.0,
            scale: 1.0,
            angle: 30.0,
        }
    }
}

impl Background {
    /// A background of `kind` with the default colors.
    pub fn new(kind: BackgroundKind) -> Self {
        Self {
            kind,
            ..Self::default()
        }
    }

    /// Average color, for thumbnails and timeline clips.
    pub fn average_color(&self) -> Rgba {
        let mut sum = [0u32; 4];
        for color in &self.colors {
            for (s, c) in sum.iter_mut().zip(color) {
                *s += *c as u32;
            }
        }
        sum.map(|s| (s / self.colors.len() as u32) as u8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_round_trip_and_average() {
        let bg = Background::new(BackgroundKind::Bokeh);
        let json = serde_json::to_string(&bg).unwrap();
        assert_eq!(serde_json::from_str::<Background>(&json).unwrap(), bg);
        let flat = Background {
            colors: [[30, 60, 90, 255]; 3],
            ..bg
        };
        assert_eq!(flat.average_color(), [30, 60, 90, 255]);
    }
}
