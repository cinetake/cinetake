//! Visual effects of a clip: freeze region, color adjustment, LUT filter, chroma key,
//! mask, rounded corners, border, drop shadow, glow and device frame.
//!
//! Every effect is optional and appears at most once per clip. The renderer applies
//! them in a fixed order: the freeze region first changes the decoded picture itself;
//! chroma key, color adjustment, LUT and custom color change the picture's colors; mask and rounded
//! corners cut its shape; the border is drawn along the remaining edge; shadow and glow
//! go behind it. A device frame shows the clip on the screen of a drawn device.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::annotation::Rgba;
use crate::time::Time;

mod motion_blur;
pub use motion_blur::MotionBlur;

/// Brightness, contrast, saturation, temperature and gamma.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColorAdjust {
    /// -1..=1, 0 = unchanged.
    pub brightness: f32,
    /// -1..=1, 0 = unchanged.
    pub contrast: f32,
    /// -1 (grey) ..= 1 (twice as saturated), 0 = unchanged.
    pub saturation: f32,
    /// -1 (cooler, bluish) ..= 1 (warmer, orange), 0 = unchanged.
    pub temperature: f32,
    /// Exponent applied as `color^(1/gamma)`: above 1 brightens the mid tones,
    /// 1 = unchanged.
    pub gamma: f32,
}

impl Default for ColorAdjust {
    fn default() -> Self {
        Self::NEUTRAL
    }
}

impl ColorAdjust {
    pub const NEUTRAL: Self = Self {
        brightness: 0.0,
        contrast: 0.0,
        saturation: 0.0,
        temperature: 0.0,
        gamma: 1.0,
    };
}

/// Built-in color looks: message id suffix (`color-preset-<id>`) and settings.
pub const COLOR_PRESETS: &[(&str, ColorAdjust)] = &[
    (
        "vivid",
        ColorAdjust {
            contrast: 0.15,
            saturation: 0.45,
            ..ColorAdjust::NEUTRAL
        },
    ),
    (
        "warm",
        ColorAdjust {
            temperature: 0.45,
            saturation: 0.1,
            ..ColorAdjust::NEUTRAL
        },
    ),
    (
        "cool",
        ColorAdjust {
            temperature: -0.45,
            ..ColorAdjust::NEUTRAL
        },
    ),
    (
        "mono",
        ColorAdjust {
            saturation: -1.0,
            contrast: 0.1,
            ..ColorAdjust::NEUTRAL
        },
    ),
    (
        "faded",
        ColorAdjust {
            brightness: 0.06,
            contrast: -0.3,
            saturation: -0.25,
            ..ColorAdjust::NEUTRAL
        },
    ),
    (
        "dramatic",
        ColorAdjust {
            brightness: -0.05,
            contrast: 0.4,
            saturation: -0.2,
            gamma: 0.9,
            ..ColorAdjust::NEUTRAL
        },
    ),
];

/// A color grading lookup table from a `.cube` file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LutFilter {
    pub path: PathBuf,
    /// Mix between the original (0) and the graded color (1).
    pub strength: f32,
}

/// Removes a background color (green or blue screen).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChromaKey {
    /// The color to remove (straight RGB).
    pub color: [u8; 3],
    /// How different from `color` a pixel may be and still be removed (0..=1).
    pub tolerance: f32,
    /// Width of the soft edge beyond the tolerance (0..=1).
    pub softness: f32,
    /// How much of the key color's tint is removed from what remains (0..=1).
    pub despill: f32,
}

impl Default for ChromaKey {
    fn default() -> Self {
        Self {
            color: [0, 177, 64],
            tolerance: 0.25,
            softness: 0.1,
            despill: 0.5,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MaskShape {
    #[default]
    Rectangle,
    Ellipse,
}

/// Shows only part of the clip.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mask {
    pub shape: MaskShape,
    /// Kept area as fractions of the clip's (uncropped) picture: left, top, width,
    /// height.
    pub rect: [f32; 4],
    /// Corner radius of rectangles in canvas pixels.
    pub radius: f32,
    /// Soft edge width in canvas pixels.
    pub feather: f32,
    /// Keep the outside instead of the inside.
    pub invert: bool,
}

impl Default for Mask {
    fn default() -> Self {
        Self {
            shape: MaskShape::Rectangle,
            rect: [0.1, 0.1, 0.8, 0.8],
            radius: 0.0,
            feather: 0.0,
            invert: false,
        }
    }
}

impl Mask {
    /// Whether the mask keeps the point `x`, `y` (fractions of the uncropped picture).
    /// Rounded corners and the soft edge are ignored.
    pub fn contains(&self, x: f32, y: f32) -> bool {
        let [left, top, width, height] = self.rect;
        let inside = match self.shape {
            MaskShape::Rectangle => x >= left && x <= left + width && y >= top && y <= top + height,
            MaskShape::Ellipse => {
                let (rx, ry) = (width / 2.0, height / 2.0);
                let dx = (x - left - rx) / rx.max(1e-6);
                let dy = (y - top - ry) / ry.max(1e-6);
                dx * dx + dy * dy <= 1.0
            }
        };
        inside != self.invert
    }
}

/// Part of the picture that keeps showing one frame of the clip's media while the rest
/// plays (e.g. to hide notifications popping up in a recording). Applied to the decoded
/// picture before every other effect.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FreezeRegion {
    pub shape: MaskShape,
    /// Area as fractions of the clip's uncropped picture in display orientation: left,
    /// top, width, height (as [`Mask::rect`]).
    pub rect: [f32; 4],
    /// Corner radius of rectangles in canvas pixels (at the clip's scale 1).
    pub radius: f32,
    /// Soft edge width in canvas pixels (at the clip's scale 1).
    pub feather: f32,
    /// Media time of the frozen frame: absolute, so trims, splits and speed changes
    /// never change what is frozen.
    pub frame: Time,
}

impl Default for FreezeRegion {
    fn default() -> Self {
        Self {
            shape: MaskShape::Rectangle,
            // Bottom right, where desktop notifications appear.
            rect: [0.70, 0.70, 0.28, 0.26],
            radius: 0.0,
            feather: 0.0,
            frame: Time::ZERO,
        }
    }
}

/// Rounds the corners of the clip's visible rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RoundedCorners {
    /// Radius in canvas pixels (at the clip's scale 1).
    pub radius: f32,
}

impl Default for RoundedCorners {
    fn default() -> Self {
        Self { radius: 24.0 }
    }
}

/// A solid line along the edge of the clip's visible shape, drawn inside it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Border {
    pub color: Rgba,
    /// Width in canvas pixels (at the clip's scale 1).
    pub width: f32,
}

impl Default for Border {
    fn default() -> Self {
        Self {
            color: [255, 255, 255, 255],
            width: 8.0,
        }
    }
}

/// A soft shadow behind the clip that follows its shape.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DropShadow {
    /// Shadow color; alpha is the opacity.
    pub color: Rgba,
    /// Offset in canvas pixels (x right, y down).
    pub offset: [f32; 2],
    /// Blur radius in canvas pixels.
    pub blur: f32,
}

impl Default for DropShadow {
    fn default() -> Self {
        Self {
            color: [0, 0, 0, 150],
            offset: [10.0, 14.0],
            blur: 28.0,
        }
    }
}

/// A colored halo around the clip's shape.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Glow {
    pub color: Rgba,
    /// Reach in canvas pixels.
    pub radius: f32,
    /// 0..=2, 1 = normal.
    pub intensity: f32,
}

impl Default for Glow {
    fn default() -> Self {
        Self {
            color: [255, 214, 110, 255],
            radius: 32.0,
            intensity: 1.0,
        }
    }
}

/// Device designs a clip can be shown in. All designs are generic and drawn by the
/// program itself.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DeviceKind {
    #[default]
    Laptop,
    Monitor,
    Phone,
    Tablet,
    Browser,
}

impl DeviceKind {
    pub const ALL: [DeviceKind; 5] = [
        DeviceKind::Laptop,
        DeviceKind::Monitor,
        DeviceKind::Phone,
        DeviceKind::Tablet,
        DeviceKind::Browser,
    ];
}

/// Shows the clip on the screen of a drawn device; the device grows around the clip's
/// rectangle.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceFrame {
    pub kind: DeviceKind,
    /// Light instead of dark finish.
    pub light: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VisualEffects {
    /// Transform-only temporal exposure on this clip's owning timeline.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub motion_blur: Option<MotionBlur>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matte: Option<crate::matte::Matte>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chroma_key: Option<ChromaKey>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<ColorAdjust>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lut: Option<LutFilter>,
    /// Validated self-contained RGB expression; application/render admission is separate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_color: Option<crate::custom_color::CustomColorEffect>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mask: Option<Mask>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corners: Option<RoundedCorners>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border: Option<Border>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shadow: Option<DropShadow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub glow: Option<Glow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_frame: Option<DeviceFrame>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub freeze: Option<FreezeRegion>,
}

impl VisualEffects {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_effects_are_not_written_and_old_files_load() {
        let effects = VisualEffects::default();
        assert!(effects.is_empty());
        assert_eq!(serde_json::to_string(&effects).unwrap(), "{}");
        let loaded: VisualEffects = serde_json::from_str("{}").unwrap();
        assert!(loaded.is_empty());
    }

    #[test]
    fn effects_round_trip() {
        let effects = VisualEffects {
            custom_color: None,
            motion_blur: None,
            matte: None,
            chroma_key: Some(ChromaKey::default()),
            color: Some(COLOR_PRESETS[0].1),
            lut: Some(LutFilter {
                path: "look.cube".into(),
                strength: 0.8,
            }),
            mask: Some(Mask {
                shape: MaskShape::Ellipse,
                invert: true,
                ..Mask::default()
            }),
            corners: Some(RoundedCorners::default()),
            border: Some(Border::default()),
            shadow: Some(DropShadow::default()),
            glow: Some(Glow::default()),
            device_frame: Some(DeviceFrame {
                kind: DeviceKind::Phone,
                light: true,
            }),
            freeze: Some(FreezeRegion {
                shape: MaskShape::Ellipse,
                radius: 12.0,
                feather: 4.0,
                frame: Time::from_millis(1_500),
                ..FreezeRegion::default()
            }),
        };
        let json = serde_json::to_string(&effects).unwrap();
        let back: VisualEffects = serde_json::from_str(&json).unwrap();
        assert_eq!(back, effects);
    }

    #[test]
    fn freeze_regions_keep_their_frame_and_load_with_defaults() {
        let region = FreezeRegion {
            frame: Time(1_411_200_000),
            ..FreezeRegion::default()
        };
        let json = serde_json::to_string(&region).unwrap();
        assert_eq!(
            json,
            r#"{"shape":"Rectangle","rect":[0.7,0.7,0.28,0.26],"radius":0.0,"feather":0.0,"frame":1411200000}"#
        );
        assert_eq!(serde_json::from_str::<FreezeRegion>(&json).unwrap(), region);
        let partial: FreezeRegion = serde_json::from_str(r#"{"frame":5}"#).unwrap();
        assert_eq!(partial.rect, FreezeRegion::default().rect);
        assert_eq!(partial.frame, Time(5));
        let effects = VisualEffects {
            freeze: Some(region),
            ..VisualEffects::default()
        };
        assert!(!effects.is_empty());
    }

    #[test]
    fn mask_contains() {
        let mask = Mask::default();
        assert!(mask.contains(0.5, 0.5));
        assert!(mask.contains(0.12, 0.12));
        assert!(!mask.contains(0.05, 0.5));
        let ellipse = Mask {
            shape: MaskShape::Ellipse,
            ..mask
        };
        assert!(ellipse.contains(0.5, 0.15));
        assert!(!ellipse.contains(0.12, 0.12), "corner of its rectangle");
        let inverted = Mask {
            invert: true,
            ..ellipse
        };
        assert!(inverted.contains(0.12, 0.12) && !inverted.contains(0.5, 0.5));
    }

    #[test]
    fn presets_have_unique_ids_and_change_something() {
        for (i, (id, adjust)) in COLOR_PRESETS.iter().enumerate() {
            assert!(COLOR_PRESETS[..i].iter().all(|(other, _)| other != id));
            assert_ne!(*adjust, ColorAdjust::NEUTRAL, "{id}");
        }
    }
}
