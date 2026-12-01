//! A project format is a draft until Apply commits one whole-project edit.

use ct_model::{EditError, EditResult, FrameRate, Project};

use crate::app::EditorApp;

/// Bounds keep custom canvases within ordinary GPU texture and memory budgets.
pub const MAX_DIMENSION: u32 = 8192;
pub const MAX_PIXELS: u64 = 32 * 1024 * 1024;
pub const MAX_RATE_COMPONENT: u32 = 1_000_000;
pub const MAX_FRAME_RATE: u32 = 240;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CanvasPreset {
    Landscape720,
    Landscape1080,
    Landscape1440,
    Landscape2160,
    Wide1200,
    Wide1600,
    Ultrawide1080,
    Ultrawide1440,
    Ultrawide1600,
    Superwide1440,
    Ultrawide2160,
    Portrait720,
    Portrait1080,
    Portrait2160,
    Square720,
    Square1080,
    Square2160,
    Classic720,
    Classic1080,
    Classic2160,
}

impl CanvasPreset {
    pub const ALL: [Self; 20] = [
        Self::Landscape720,
        Self::Landscape1080,
        Self::Landscape1440,
        Self::Landscape2160,
        Self::Wide1200,
        Self::Wide1600,
        Self::Ultrawide1080,
        Self::Ultrawide1440,
        Self::Ultrawide1600,
        Self::Superwide1440,
        Self::Ultrawide2160,
        Self::Portrait720,
        Self::Portrait1080,
        Self::Portrait2160,
        Self::Square720,
        Self::Square1080,
        Self::Square2160,
        Self::Classic720,
        Self::Classic1080,
        Self::Classic2160,
    ];

    pub fn canvas(self) -> [u32; 2] {
        match self {
            Self::Landscape720 => [1280, 720],
            Self::Landscape1080 => [1920, 1080],
            Self::Landscape1440 => [2560, 1440],
            Self::Landscape2160 => [3840, 2160],
            Self::Wide1200 => [1920, 1200],
            Self::Wide1600 => [2560, 1600],
            Self::Ultrawide1080 => [2560, 1080],
            Self::Ultrawide1440 => [3440, 1440],
            Self::Ultrawide1600 => [3840, 1600],
            Self::Superwide1440 => [5120, 1440],
            Self::Ultrawide2160 => [5120, 2160],
            Self::Portrait720 => [720, 1280],
            Self::Portrait1080 => [1080, 1920],
            Self::Portrait2160 => [2160, 3840],
            Self::Square720 => [720, 720],
            Self::Square1080 => [1080, 1080],
            Self::Square2160 => [2160, 2160],
            Self::Classic720 => [960, 720],
            Self::Classic1080 => [1440, 1080],
            Self::Classic2160 => [2880, 2160],
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Landscape720 => "project-format-landscape-720",
            Self::Landscape1080 => "project-format-landscape-1080",
            Self::Landscape1440 => "project-format-landscape-1440",
            Self::Landscape2160 => "project-format-landscape-2160",
            Self::Wide1200 => "project-format-wide-1200",
            Self::Wide1600 => "project-format-wide-1600",
            Self::Ultrawide1080 => "project-format-ultrawide-1080",
            Self::Ultrawide1440 => "project-format-ultrawide-1440",
            Self::Ultrawide1600 => "project-format-ultrawide-1600",
            Self::Superwide1440 => "project-format-superwide-1440",
            Self::Ultrawide2160 => "project-format-ultrawide-2160",
            Self::Portrait720 => "project-format-portrait-720",
            Self::Portrait1080 => "project-format-portrait-1080",
            Self::Portrait2160 => "project-format-portrait-2160",
            Self::Square720 => "project-format-square-720",
            Self::Square1080 => "project-format-square-1080",
            Self::Square2160 => "project-format-square-2160",
            Self::Classic720 => "project-format-classic-720",
            Self::Classic1080 => "project-format-classic-1080",
            Self::Classic2160 => "project-format-classic-2160",
        }
    }

    pub fn for_canvas(canvas: [u32; 2]) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|preset| preset.canvas() == canvas)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatError {
    Canvas,
    FrameRate,
}

impl FormatError {
    pub fn label(self) -> &'static str {
        match self {
            Self::Canvas => "project-format-invalid-canvas",
            Self::FrameRate => "project-format-invalid-rate",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormatDraft {
    pub canvas: [u32; 2],
    pub frame_rate: FrameRate,
}

impl FormatDraft {
    pub fn from_project(project: &Project) -> Self {
        Self {
            canvas: project.settings.canvas,
            frame_rate: project.settings.frame_rate,
        }
    }

    pub fn validate(&self) -> Result<(), FormatError> {
        let [width, height] = self.canvas;
        if !(2..=MAX_DIMENSION).contains(&width)
            || !(2..=MAX_DIMENSION).contains(&height)
            || u64::from(width) * u64::from(height) > MAX_PIXELS
        {
            return Err(FormatError::Canvas);
        }
        let FrameRate { num, den } = self.frame_rate;
        if !(1..=MAX_RATE_COMPONENT).contains(&num)
            || !(1..=MAX_RATE_COMPONENT).contains(&den)
            || num < den
            || u64::from(num) > u64::from(MAX_FRAME_RATE) * u64::from(den)
        {
            return Err(FormatError::FrameRate);
        }
        Ok(())
    }

    /// Only output settings change; timeline clocks and explicit group canvases stay.
    pub fn apply(self, project: &mut Project) -> EditResult<()> {
        self.validate().map_err(|_| EditError::InvalidTime)?;
        project.settings.canvas = self.canvas;
        project.settings.frame_rate = self.frame_rate;
        Ok(())
    }
}

#[derive(Default)]
pub struct FormatState {
    pub draft: Option<FormatDraft>,
}

impl FormatState {
    pub fn is_open(&self) -> bool {
        self.draft.is_some()
    }
}

pub fn open(app: &mut EditorApp) {
    app.finish_live_edit();
    app.state.project_format.draft = Some(FormatDraft::from_project(app.root_project()));
}

#[cfg(test)]
mod presets_tests;
#[cfg(test)]
mod tests;
