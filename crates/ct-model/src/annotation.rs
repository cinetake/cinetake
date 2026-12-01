//! Annotations: text boxes, shapes, arrows and lines, and region effects (blur,
//! pixelate, highlight, spotlight).
//!
//! An annotation lives in a clip ([`crate::ClipSource::Annotation`]); the clip's
//! transform places it on the canvas. `size` is the box in canvas pixels before the
//! clip's scale is applied.

use serde::{Deserialize, Serialize};

mod audio_levels;
mod audio_source;
mod freehand;
mod spectrum;
mod waveform;
pub use audio_source::AudioVisualizerSource;
pub use freehand::{FreehandStroke, MAX_FREEHAND_POINTS};
pub use spectrum::{SpectrumBandCount, SpectrumInnerRadius, SpectrumStyle};
pub use waveform::WaveformDisplayWindow;

/// RGBA, straight alpha.
pub type Rgba = [u8; 4];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Annotation {
    pub kind: AnnotationKind,
    /// Width and height of the box in canvas pixels.
    pub size: [f32; 2],
    #[serde(default)]
    pub style: ShapeStyle,
    /// Text inside the box (shapes only).
    #[serde(default)]
    pub text: Option<TextBlock>,
    /// Animated stroke drawing; absent for ordinary annotations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sketch: Option<crate::sketch::Sketch>,
    /// Editable vertices; turning sketch animation off preserves this geometry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub freehand: Option<Box<FreehandStroke>>,
    /// Local visualizer source; measured signals and runtime scope stay unsaved.
    #[serde(default, skip_serializing_if = "AudioVisualizerSource::is_composition")]
    pub audio_source: AudioVisualizerSource,
    /// Display bands per channel; the canonical runtime analysis remains 32 bands.
    #[serde(default, skip_serializing_if = "SpectrumBandCount::is_default")]
    pub spectrum_bands: SpectrumBandCount,
    /// Trailing waveform display duration; the canonical analysis remains unchanged.
    #[serde(default, skip_serializing_if = "WaveformDisplayWindow::is_default")]
    pub waveform_window_ms: WaveformDisplayWindow,
    /// Spectrum drawing style; bars are the default and are not written.
    #[serde(default, skip_serializing_if = "SpectrumStyle::is_default")]
    pub spectrum_style: SpectrumStyle,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum AnnotationKind {
    Shape(ShapeKind),
    /// A straight line through the middle of the box, from left to right; the clip's
    /// rotation gives its direction.
    Line {
        start: LineEnd,
        end: LineEnd,
    },
    /// An effect on everything below inside the box.
    Effect(RegionEffect),
    /// Two bars driven by the enclosing composition's runtime stereo levels.
    AudioLevelBars,
    /// The enclosing composition's trailing signed stereo envelope.
    AudioWaveform,
    /// The enclosing composition's stereo spectrum, drawn as frequency-ordered
    /// lanes of bars, radial bars or a line (see [`Annotation::spectrum_style`]).
    AudioSpectrum,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShapeKind {
    Rectangle,
    /// Uses [`ShapeStyle::corner_radius`].
    RoundedRectangle,
    Ellipse,
    Triangle,
    /// Rounded rectangle with a tail at the lower left.
    SpeechBubble,
}

impl ShapeKind {
    pub const ALL: [ShapeKind; 5] = [
        ShapeKind::Rectangle,
        ShapeKind::RoundedRectangle,
        ShapeKind::Ellipse,
        ShapeKind::Triangle,
        ShapeKind::SpeechBubble,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LineEnd {
    #[default]
    None,
    Arrow,
    Dot,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RegionEffect {
    pub kind: EffectKind,
    pub ellipse: bool,
    /// Blur radius or pixel block size in canvas pixels; spotlight dimming (0..=1);
    /// highlight strength (0..=1).
    pub amount: f32,
    /// Soft edge width in canvas pixels.
    pub feather: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EffectKind {
    Blur,
    Pixelate,
    /// Tints the area like a highlighter (multiplies with the fill color).
    Highlight,
    /// Darkens everything outside the area.
    Spotlight,
}

impl EffectKind {
    pub const ALL: [EffectKind; 4] = [
        EffectKind::Blur,
        EffectKind::Pixelate,
        EffectKind::Highlight,
        EffectKind::Spotlight,
    ];

    /// Useful range of [`RegionEffect::amount`].
    pub fn amount_range(self) -> std::ops::RangeInclusive<f32> {
        match self {
            EffectKind::Blur => 1.0..=100.0,
            EffectKind::Pixelate => 2.0..=200.0,
            EffectKind::Highlight | EffectKind::Spotlight => 0.0..=1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    pub color: Rgba,
    pub width: f32,
    #[serde(default)]
    pub dashed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Shadow {
    pub color: Rgba,
    /// Offset in canvas pixels (x right, y down).
    pub offset: [f32; 2],
    /// Blur radius in canvas pixels.
    pub blur: f32,
}

impl Default for Shadow {
    fn default() -> Self {
        Self {
            color: [0, 0, 0, 140],
            offset: [4.0, 6.0],
            blur: 8.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShapeStyle {
    pub fill: Option<Rgba>,
    pub stroke: Option<Stroke>,
    pub corner_radius: f32,
    pub shadow: Option<Shadow>,
}

impl Default for ShapeStyle {
    fn default() -> Self {
        Self {
            fill: Some([255, 255, 255, 255]),
            stroke: None,
            corner_radius: 16.0,
            shadow: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum HAlign {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum VAlign {
    Top,
    #[default]
    Middle,
    Bottom,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextBlock {
    pub text: String,
    /// Font family name; unknown families fall back to the default sans-serif font.
    pub font: String,
    /// Font size in canvas pixels.
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub color: Rgba,
    pub align: HAlign,
    pub valign: VAlign,
    pub outline: Option<Stroke>,
    /// Distance between the box edge and the text in canvas pixels.
    pub padding: f32,
    /// Line height as a multiple of the font size.
    pub line_height: f32,
}

impl Default for TextBlock {
    fn default() -> Self {
        Self {
            text: String::new(),
            font: DEFAULT_FONT.into(),
            size: 64.0,
            bold: false,
            italic: false,
            color: [20, 20, 24, 255],
            align: HAlign::Center,
            valign: VAlign::Middle,
            outline: None,
            padding: 24.0,
            line_height: 1.2,
        }
    }
}

/// Family used for new text; resolved to the platform's sans-serif font if missing.
pub const DEFAULT_FONT: &str = "Sans Serif";

impl Annotation {
    /// Offsets clip-relative drawing times when the clip's start changes.
    pub fn shift(&mut self, delta: crate::Time) {
        if let Some(sketch) = &mut self.sketch {
            sketch.progress.shift(delta);
        }
    }

    pub fn map_times(&mut self, f: impl Fn(crate::Time) -> crate::Time) {
        if let Some(sketch) = &mut self.sketch {
            sketch.progress.map_times(f);
        }
    }

    pub fn split_at(&mut self, local: crate::Time) {
        if let Some(sketch) = &mut self.sketch {
            sketch.progress.split_at(local);
        }
    }

    /// Keeps drawing progress at the picture where a hold inserts time, rather
    /// than stretching the segment leading up to the insertion.
    pub fn prepare_time_shift(&mut self, at: crate::Time, delta: crate::Time) {
        let Some(sketch) = &mut self.sketch else {
            return;
        };
        let progress = &mut sketch.progress;
        if delta > crate::Time::ZERO {
            let held = progress.at(at);
            progress.split_at(at);
            progress.split_at(at - crate::Time(1));
            if let Some(key) = progress
                .keyframes
                .iter_mut()
                .find(|key| key.time == at - crate::Time(1))
            {
                key.value = held;
                key.easing = crate::Easing::Hold;
            }
        } else if delta < crate::Time::ZERO {
            progress.split_at(at + delta);
            progress.split_at(at);
        }
    }

    pub fn cut_out(&mut self, from: crate::Time, to: crate::Time) {
        if let Some(sketch) = &mut self.sketch {
            sketch.progress.cut_out(from, to);
        }
    }

    pub fn baked_at(&self, local: crate::Time) -> Self {
        let mut annotation = self.clone();
        if let Some(sketch) = &mut annotation.sketch {
            sketch.progress = crate::Animatable::constant(sketch.at(local));
        }
        annotation
    }

    /// A text box without background.
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            kind: AnnotationKind::Shape(ShapeKind::Rectangle),
            size: [900.0, 200.0],
            style: ShapeStyle {
                fill: None,
                ..ShapeStyle::default()
            },
            text: Some(TextBlock {
                text: text.into(),
                color: [255, 255, 255, 255],
                ..TextBlock::default()
            }),
            sketch: None,
            freehand: None,
            audio_source: Default::default(),
            spectrum_bands: Default::default(),
            waveform_window_ms: Default::default(),
            spectrum_style: Default::default(),
        }
    }

    /// A filled shape with optional text.
    pub fn shape(kind: ShapeKind, fill: Rgba) -> Self {
        Self {
            kind: AnnotationKind::Shape(kind),
            size: [600.0, 300.0],
            style: ShapeStyle {
                fill: Some(fill),
                ..ShapeStyle::default()
            },
            text: None,
            sketch: None,
            freehand: None,
            audio_source: Default::default(),
            spectrum_bands: Default::default(),
            waveform_window_ms: Default::default(),
            spectrum_style: Default::default(),
        }
    }

    /// An arrow pointing right (rotate the clip to point elsewhere).
    pub fn arrow(color: Rgba) -> Self {
        Self {
            kind: AnnotationKind::Line {
                start: LineEnd::None,
                end: LineEnd::Arrow,
            },
            size: [500.0, 60.0],
            style: ShapeStyle {
                fill: None,
                stroke: Some(Stroke {
                    color,
                    width: 12.0,
                    dashed: false,
                }),
                corner_radius: 0.0,
                shadow: None,
            },
            text: None,
            sketch: None,
            freehand: None,
            audio_source: Default::default(),
            spectrum_bands: Default::default(),
            waveform_window_ms: Default::default(),
            spectrum_style: Default::default(),
        }
    }

    pub fn effect(kind: EffectKind) -> Self {
        let amount = match kind {
            EffectKind::Blur => 24.0,
            EffectKind::Pixelate => 24.0,
            EffectKind::Highlight => 1.0,
            EffectKind::Spotlight => 0.6,
        };
        Self {
            kind: AnnotationKind::Effect(RegionEffect {
                kind,
                ellipse: kind == EffectKind::Spotlight,
                amount,
                feather: if kind == EffectKind::Spotlight {
                    24.0
                } else {
                    0.0
                },
            }),
            size: [600.0, 300.0],
            style: ShapeStyle {
                fill: (kind == EffectKind::Highlight).then_some([255, 236, 64, 255]),
                stroke: None,
                corner_radius: 0.0,
                shadow: None,
            },
            text: None,
            sketch: None,
            freehand: None,
            audio_source: Default::default(),
            spectrum_bands: Default::default(),
            waveform_window_ms: Default::default(),
            spectrum_style: Default::default(),
        }
    }

    /// Whether the annotation is drawn from an image (shapes, lines, text) rather than
    /// computed from the layers below (effects).
    pub fn is_drawn(&self) -> bool {
        !matches!(self.kind, AnnotationKind::Effect(_))
    }

    /// Stable fingerprint of everything that affects the drawn image.
    pub fn fingerprint(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        // JSON is a convenient canonical form (floats included).
        serde_json::to_string(self)
            .unwrap_or_default()
            .hash(&mut hasher);
        hasher.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_roundtrip() {
        for a in [
            Annotation::text("Hello, мир"),
            Annotation::shape(ShapeKind::SpeechBubble, [10, 20, 30, 255]),
            Annotation::arrow([255, 0, 0, 255]),
            Annotation::effect(EffectKind::Spotlight),
        ] {
            let json = serde_json::to_string(&a).unwrap();
            assert_eq!(serde_json::from_str::<Annotation>(&json).unwrap(), a);
        }
    }

    #[test]
    fn fingerprint_follows_content() {
        let a = Annotation::text("A");
        let mut b = a.clone();
        assert_eq!(a.fingerprint(), b.fingerprint());
        b.text.as_mut().unwrap().text = "B".into();
        assert_ne!(a.fingerprint(), b.fingerprint());
    }
}
