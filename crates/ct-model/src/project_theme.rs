//! Project annotation colors and fonts. Applying a theme changes style values only;
//! rendering continues to use the ordinary annotation primitives.

use serde::{Deserialize, Serialize};

use crate::annotation::Rgba;
use crate::{Annotation, ClipSource, Project};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemePalette {
    pub fill: Rgba,
    pub text: Rgba,
    pub stroke: Rgba,
    pub shadow: Rgba,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectTheme {
    pub palette: ThemePalette,
    /// Installed font family; unavailable families use the shared renderer fallback.
    pub font: String,
}

impl Default for ProjectTheme {
    fn default() -> Self {
        ThemePreset::Studio.theme()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ThemeError {
    #[error("font family must contain 1–256 characters without control characters")]
    InvalidFont,
    #[error("invalid group nesting: {0}")]
    InvalidNesting(String),
}

impl ProjectTheme {
    pub fn validate(&self) -> Result<(), ThemeError> {
        if self.font.trim().is_empty()
            || self.font.chars().count() > 256
            || self.font.chars().any(char::is_control)
        {
            return Err(ThemeError::InvalidFont);
        }
        Ok(())
    }

    /// Existing absent styles stay absent. Geometry, text content, text size and
    /// animation clocks are never changed by a theme.
    pub fn apply_to_annotation(&self, annotation: &mut Annotation) {
        if let Some(fill) = &mut annotation.style.fill {
            *fill = self.palette.fill;
        }
        if let Some(stroke) = &mut annotation.style.stroke {
            stroke.color = self.palette.stroke;
        }
        if let Some(shadow) = &mut annotation.style.shadow {
            shadow.color = self.palette.shadow;
        }
        if let Some(text) = &mut annotation.text {
            text.font = self.font.clone();
            text.color = self.palette.text;
            if let Some(outline) = &mut text.outline {
                outline.color = self.palette.stroke;
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemePreset {
    Studio,
    Paper,
    Ember,
}

impl ThemePreset {
    pub const ALL: [Self; 3] = [Self::Studio, Self::Paper, Self::Ember];

    pub fn label(self) -> &'static str {
        match self {
            Self::Studio => "project-theme-preset-studio",
            Self::Paper => "project-theme-preset-paper",
            Self::Ember => "project-theme-preset-ember",
        }
    }

    /// Original palettes made for the application, using installed font families.
    pub fn theme(self) -> ProjectTheme {
        let (palette, font) = match self {
            Self::Studio => (
                ThemePalette {
                    fill: [31, 40, 57, 255],
                    text: [245, 249, 255, 255],
                    stroke: [101, 182, 255, 255],
                    shadow: [4, 10, 20, 140],
                },
                "Sans Serif",
            ),
            Self::Paper => (
                ThemePalette {
                    fill: [245, 240, 230, 255],
                    text: [38, 42, 37, 255],
                    stroke: [56, 111, 92, 255],
                    shadow: [35, 32, 26, 100],
                },
                "Sans Serif",
            ),
            Self::Ember => (
                ThemePalette {
                    fill: [63, 29, 28, 255],
                    text: [255, 245, 231, 255],
                    stroke: [242, 151, 88, 255],
                    shadow: [24, 8, 10, 150],
                },
                "Sans Serif",
            ),
        };
        ProjectTheme {
            palette,
            font: font.into(),
        }
    }
}

impl Project {
    /// Sets the default for future annotations and restyles all existing annotation
    /// clips recursively. The caller records this entire command as one undo step.
    pub fn apply_theme(&mut self, mut theme: ProjectTheme) -> Result<usize, ThemeError> {
        theme.validate()?;
        self.timeline
            .validate_group_nesting()
            .map_err(ThemeError::InvalidNesting)?;
        theme.font = theme.font.trim().to_owned();
        let mut changed = 0;
        self.timeline.for_each_clip_mut(|clip| {
            if let ClipSource::Annotation(annotation) = &mut clip.source {
                let before = annotation.clone();
                theme.apply_to_annotation(annotation);
                changed += usize::from(*annotation != before);
            }
        });
        self.theme = Some(theme);
        Ok(changed)
    }

    /// Styles a newly created annotation before its clip is inserted.
    pub fn theme_annotation(&self, annotation: &mut Annotation) {
        if let Some(theme) = &self.theme {
            theme.apply_to_annotation(annotation);
        }
    }
}
