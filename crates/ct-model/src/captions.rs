//! Caption cues, text styles and lossless subtitle document interchange.

use serde::{Deserialize, Serialize};

use crate::Time;
use crate::annotation::{Annotation, Rgba, TextBlock};

mod encoding;
mod fade;
mod ids;
mod motion;
mod parser;
mod slide_in;
pub use encoding::decode_text;
pub use fade::CaptionFade;
pub(crate) use ids::CaptionIds;
pub use motion::{CaptionMotion, CaptionMotionPose, CaptionMotionStyle};
pub use slide_in::CaptionSlideIn;
#[cfg(test)]
mod tests;
mod timing;
mod typewriter;
pub use typewriter::CaptionTypewriter;

pub use parser::CaptionError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CaptionFormat {
    Srt,
    WebVtt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CaptionId(pub u64);

/// Caption appearance in canvas pixels. `text.text` is unused; the cue owns its text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CaptionStyle {
    pub text: TextBlock,
    pub background: Option<Rgba>,
    pub margin: f32,
}

impl Default for CaptionStyle {
    fn default() -> Self {
        Self {
            text: TextBlock {
                size: 48.0,
                color: [255; 4],
                padding: 12.0,
                ..TextBlock::default()
            },
            background: Some([0, 0, 0, 180]),
            margin: 64.0,
        }
    }
}

impl CaptionStyle {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Caption {
    pub id: CaptionId,
    pub start: Time,
    pub end: Time,
    pub text: String,
    #[serde(default, skip_serializing_if = "CaptionStyle::is_default")]
    pub style: CaptionStyle,
    /// Optional cue-local opacity. Runtime rendering is connected separately.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fade: Option<CaptionFade>,
    /// Optional cue-local visual reveal progress. Original text stays complete.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub typewriter: Option<CaptionTypewriter>,
    /// Optional whole-cue horizontal entry animation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slide_in: Option<CaptionSlideIn>,
    /// Optional whole-cue entrance motion (Pop, Grow, Bounce, Rise) with an
    /// optional matching exit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<CaptionMotion>,
    /// Optional original cue identifier, including non-numeric WebVTT identifiers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identifier: Option<String>,
    /// Timing-line settings are kept verbatim even when not interpreted visually.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub settings: String,
}

impl Caption {
    pub fn contains(&self, time: Time) -> bool {
        self.start <= time && time < self.end
    }

    /// Presence check for subtitle interchange and scoped timing admission.
    pub fn has_visual_animation(&self) -> bool {
        self.visual_curves().next().is_some()
    }

    /// Curves retain their cue-local clock through edits and validation.
    pub fn visual_curves(&self) -> impl Iterator<Item = &CaptionFade> {
        self.fade
            .iter()
            .chain(self.typewriter.iter().map(|effect| &effect.reveal))
            .chain(self.slide_in.iter().map(|effect| &effect.progress))
            .chain(self.motion.iter().map(|effect| &effect.progress))
    }

    /// Shared text primitive for caption preview and burned-in export.
    pub fn annotation(&self, canvas: [u32; 2]) -> Annotation {
        let mut annotation = Annotation::text(&self.text);
        let mut text = self.style.text.clone();
        text.text = self.text.clone();
        let width = (canvas[0] as f32 * 0.9 - 2.0 * text.padding).max(text.size);
        let lines = self
            .text
            .lines()
            .map(|line| {
                (line.chars().count() as f32 * text.size * 0.6 / width)
                    .ceil()
                    .max(1.0)
            })
            .sum::<f32>()
            .max(1.0);
        annotation.size = [
            canvas[0] as f32 * 0.9,
            (text.size * text.line_height * lines + 2.0 * text.padding).min(canvas[1] as f32),
        ];
        annotation.style.fill = self.style.background;
        annotation.text = Some(text);
        annotation
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Original {
    format: CaptionFormat,
    text: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CaptionTrack {
    pub cues: Vec<Caption>,
    /// Caption text stays fixed unless explicitly assigned to this camera.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub camera_follow: bool,
    /// Keeping the original document allows exact unchanged round trips, including
    /// BOM, line endings, blank lines, comments and unsupported VTT extensions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    original: Option<Original>,
}

impl CaptionTrack {
    pub fn is_empty(&self) -> bool {
        self.cues.is_empty() && self.original.is_none() && !self.camera_follow
    }

    pub fn end(&self) -> Time {
        self.cues.iter().map(|c| c.end).max().unwrap_or(Time::ZERO)
    }

    pub fn cue(&self, id: CaptionId) -> Option<&Caption> {
        self.cues.iter().find(|c| c.id == id)
    }

    pub fn cue_mut(&mut self, id: CaptionId) -> Option<&mut Caption> {
        self.cues.iter_mut().find(|c| c.id == id)
    }

    pub fn add(&mut self, start: Time, end: Time, text: String) -> CaptionId {
        let id = CaptionIds::new(&self.cues).fresh();
        self.insert_default(id, start, end, text);
        id
    }

    /// Retain identities for the caller's compound edit, even after cue removal.
    /// Reservations are runtime caller data, never persistent/history-wide state.
    pub fn add_with_reserved(
        &mut self,
        start: Time,
        end: Time,
        text: String,
        reserved: &mut std::collections::HashSet<CaptionId>,
    ) -> CaptionId {
        reserved.extend(self.cues.iter().map(|cue| cue.id));
        let id = CaptionIds::with_reserved(&self.cues, reserved).fresh();
        reserved.insert(id);
        self.insert_default(id, start, end, text);
        id
    }

    fn insert_default(&mut self, id: CaptionId, start: Time, end: Time, text: String) {
        let start = start.max(Time::ZERO);
        self.cues.push(Caption {
            id,
            start,
            end: end.max(start + Time::from_millis(1)),
            text,
            style: CaptionStyle::default(),
            fade: None,
            typewriter: None,
            slide_in: None,
            motion: None,
            identifier: None,
            settings: String::new(),
        });
        self.sort();
    }

    pub fn sort(&mut self) {
        self.cues.sort_by_key(|c| (c.start, c.id.0));
    }

    pub fn validate(&self) -> Result<(), String> {
        self.validate_fades()?;
        let mut ids = std::collections::HashSet::new();
        for cue in &self.cues {
            if cue.start < Time::ZERO || cue.end <= cue.start || !ids.insert(cue.id) {
                return Err("invalid caption timing or duplicate caption identifier".into());
            }
            let t = &cue.style.text;
            if !t.size.is_finite()
                || t.size <= 0.0
                || !t.padding.is_finite()
                || t.padding < 0.0
                || !t.line_height.is_finite()
                || t.line_height <= 0.0
                || !cue.style.margin.is_finite()
                || cue.style.margin < 0.0
            {
                return Err("invalid caption style".into());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "captions/reserved_ids_tests.rs"]
mod reserved_ids_tests;
