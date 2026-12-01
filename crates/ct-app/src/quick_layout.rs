//! Portable post-recording geometry. The result uses ordinary editable clip values.

use ct_engine::composition::{fitted_size, visual_source};
use ct_model::effects::{Border, DropShadow, Mask, MaskShape, RoundedCorners};
use ct_model::{Animatable, ClipId, Project};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aspect {
    Current,
    Landscape,
    Portrait,
    Square,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameStyle {
    None,
    Border,
    Soft,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraShape {
    Rectangle,
    Circle,
    Hidden,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LayoutOptions {
    pub aspect: Aspect,
    pub background: [u8; 4],
    pub padding: f32,
    pub frame: FrameStyle,
    pub camera_shape: CameraShape,
    pub camera_size: f32,
    pub camera_corner: Corner,
}

impl LayoutOptions {
    pub fn from_project(project: &Project) -> Self {
        Self {
            aspect: Aspect::Current,
            background: project.settings.background,
            padding: 0.0,
            frame: FrameStyle::None,
            camera_shape: CameraShape::Rectangle,
            camera_size: crate::recording_layout::PIP_WIDTH,
            camera_corner: Corner::BottomRight,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutError {
    InvalidValue,
    MissingVisualClip,
    Locked,
}

/// Builds a complete candidate first, so failed commands cannot partially restyle
/// the screen or resize the canvas. Audio, links, source times and edits are retained.
pub fn apply(
    project: &mut Project,
    screen: ClipId,
    camera: Option<ClipId>,
    options: &LayoutOptions,
) -> Result<(), LayoutError> {
    if !options.padding.is_finite()
        || !(0.0..=0.2).contains(&options.padding)
        || !options.camera_size.is_finite()
        || !(0.1..=0.5).contains(&options.camera_size)
        || camera == Some(screen)
    {
        return Err(LayoutError::InvalidValue);
    }
    for id in [Some(screen), camera].into_iter().flatten() {
        let location = project
            .timeline
            .find(id)
            .ok_or(LayoutError::MissingVisualClip)?;
        if project.timeline.tracks[location.track].locked {
            return Err(LayoutError::Locked);
        }
        if visual_source(project, project.timeline.clip(id).unwrap()).is_none() {
            return Err(LayoutError::MissingVisualClip);
        }
    }
    let mut next = project.clone();
    let canvas = match options.aspect {
        Aspect::Current => next.settings.canvas,
        Aspect::Landscape => [1920, 1080],
        Aspect::Portrait => [1080, 1920],
        Aspect::Square => [1080, 1080],
    };
    next.settings.canvas = canvas;
    next.settings.background = options.background;
    let location = next.timeline.find(screen).unwrap();
    let screen = &mut next.timeline.tracks[location.track].clips[location.index];
    screen.transform.scale = Animatable::constant(1.0 - 2.0 * options.padding);
    screen.transform.position = Animatable::constant([0.0; 2]);
    screen.effects.border = (options.frame != FrameStyle::None).then(Border::default);
    screen.effects.shadow = (options.frame == FrameStyle::Soft).then(DropShadow::default);
    screen.effects.corners = (options.frame == FrameStyle::Soft).then(RoundedCorners::default);
    if let Some(camera) = camera {
        let size = visual_source(&next, next.timeline.clip(camera).unwrap())
            .unwrap()
            .0;
        let fitted = fitted_size(size, canvas);
        let circle = options.camera_shape == CameraShape::Circle;
        let visible = if circle {
            [fitted[0].min(fitted[1]); 2]
        } else {
            fitted
        };
        let scale = (canvas[0] as f32 * options.camera_size / visible[0])
            .min(canvas[1] as f32 * 0.4 / visible[1]);
        let margin = (canvas[0] as f32 * crate::recording_layout::PIP_MARGIN).round();
        let x = canvas[0] as f32 / 2.0 - margin - visible[0] * scale / 2.0;
        let y = canvas[1] as f32 / 2.0 - margin - visible[1] * scale / 2.0;
        let location = next.timeline.find(camera).unwrap();
        let clip = &mut next.timeline.tracks[location.track].clips[location.index];
        clip.transform.scale = Animatable::constant(scale);
        clip.transform.position = Animatable::constant([
            if matches!(options.camera_corner, Corner::TopLeft | Corner::BottomLeft) {
                -x
            } else {
                x
            },
            if matches!(options.camera_corner, Corner::TopLeft | Corner::TopRight) {
                -y
            } else {
                y
            },
        ]);
        clip.transform.opacity =
            Animatable::constant(if options.camera_shape == CameraShape::Hidden {
                0.0
            } else {
                1.0
            });
        clip.transform.crop = ct_model::Animatable::constant([0.0; 4]);
        clip.effects.mask = if circle {
            let w = visible[0] / fitted[0];
            let h = visible[1] / fitted[1];
            let left = (1.0 - w) / 2.0;
            let top = (1.0 - h) / 2.0;
            clip.transform.crop = ct_model::Animatable::constant([left, top, left, top]);
            Some(Mask {
                shape: MaskShape::Ellipse,
                rect: [left, top, w, h],
                ..Default::default()
            })
        } else {
            None
        };
    }
    *project = next;
    Ok(())
}
