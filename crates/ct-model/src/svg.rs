//! Embedded SVG geometry. Project loading and file import share these limits.
use serde::{Deserialize, Serialize};

pub const MAX_SVG_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_SVG_SHAPES: usize = 512;
pub const MAX_SVG_COMMANDS: usize = 10_000;
pub const MAX_SVG_VIEWPORT: u32 = 8192;
pub const MAX_SVG_NAME: usize = 256;
const MAX_COMPONENT: f64 = 1_000_000.0;
const MAX_TRANSFORMED: f64 = 10_000_000.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SvgArtwork {
    pub name: String,
    pub viewport: [u32; 2],
    pub shapes: Vec<SvgShape>,
    /// One owned local rectangular clip per referenced leaf shape.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "clip_rect::deserialize_rects"
    )]
    pub clip_rects: Vec<SvgClipRect>,
    /// Disjoint ranges composited once, after each range's fills and strokes.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "opacity::deserialize_groups"
    )]
    pub opacity_groups: Vec<SvgOpacityGroup>,
    /// Independent owned gradient data for exactly one paint slot each.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "gradient::deserialize_gradients"
    )]
    pub gradients: Vec<SvgGradient>,
}

mod clip_rect;
pub use clip_rect::SvgClipRect;

mod opacity;
pub use opacity::SvgOpacityGroup;
mod gradient;
pub use gradient::{
    MAX_SVG_FOCAL_RATIO, MAX_SVG_GRADIENT_STOPS, MAX_SVG_GRADIENTS, SvgGradient, SvgGradientSpread,
    SvgGradientStop, SvgLinearGradient, SvgRadialGradient,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SvgShape {
    pub path: Vec<SvgCommand>,
    /// Maps the path from its local coordinates into the artwork viewport.
    pub transform: [f64; 6],
    pub fill: Option<SvgFill>,
    pub stroke: Option<SvgStroke>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum SvgCommand {
    Move([f64; 2]),
    Line([f64; 2]),
    Quad([f64; 2], [f64; 2]),
    Cubic([f64; 2], [f64; 2], [f64; 2]),
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SvgPaint {
    pub original: [u8; 4],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub override_color: Option<[u8; 4]>,
    pub opacity: f32,
    /// Index into the owning SVG artwork's independent gradient table.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gradient: Option<usize>,
}

impl SvgPaint {
    pub fn color(&self) -> [u8; 4] {
        self.override_color.unwrap_or(self.original)
    }

    fn valid(self) -> bool {
        (0.0..=1.0).contains(&self.opacity)
            && (self.gradient.is_none()
                || (self.original == [255; 4] && self.override_color.is_none()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SvgFill {
    pub paint: SvgPaint,
    pub even_odd: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SvgStroke {
    pub paint: SvgPaint,
    pub width: f64,
    pub cap: SvgCap,
    pub join: SvgJoin,
    pub miter_limit: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dash: Option<SvgDash>,
}

mod dash;
pub use dash::{MAX_SVG_DASH_WORK, SvgDash};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SvgCap {
    Butt,
    Round,
    Square,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SvgJoin {
    Miter,
    Round,
    Bevel,
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("invalid embedded SVG {0}")]
pub struct SvgError(&'static str);

impl SvgArtwork {
    pub fn uses_clip_rects(&self) -> bool {
        !self.clip_rects.is_empty()
    }
    pub fn uses_gradients(&self) -> bool {
        !self.gradients.is_empty()
            || self.shapes.iter().any(|shape| {
                shape.fill.is_some_and(|fill| fill.paint.gradient.is_some())
                    || shape
                        .stroke
                        .is_some_and(|stroke| stroke.paint.gradient.is_some())
            })
    }
    pub fn uses_gradient_spread(&self) -> bool {
        self.gradients
            .iter()
            .any(|gradient| !gradient.spread().is_pad())
    }
    pub fn uses_stop_opacity(&self) -> bool {
        self.gradients
            .iter()
            .any(|gradient| gradient.stops().iter().any(|stop| stop.opacity.is_some()))
    }
    pub fn uses_radial_gradients(&self) -> bool {
        self.gradients
            .iter()
            .any(|gradient| gradient.as_radial().is_some())
    }
    pub fn uses_radial_focal(&self) -> bool {
        self.gradients.iter().any(|gradient| {
            gradient
                .as_radial()
                .is_some_and(|radial| radial.focal.is_some())
        })
    }
    pub fn uses_opacity_groups(&self) -> bool {
        !self.opacity_groups.is_empty()
    }
    pub fn uses_dashes(&self) -> bool {
        self.shapes
            .iter()
            .any(|shape| shape.stroke.is_some_and(|stroke| stroke.dash.is_some()))
    }

    pub fn validate(&self) -> Result<(), SvgError> {
        if self.name.trim().is_empty()
            || self.name.len() > MAX_SVG_NAME
            || self.name.chars().any(char::is_control)
        {
            return Err(SvgError("name"));
        }
        if self
            .viewport
            .iter()
            .any(|&v| !(1..=MAX_SVG_VIEWPORT).contains(&v))
        {
            return Err(SvgError("viewport"));
        }
        if self.shapes.is_empty() || self.shapes.len() > MAX_SVG_SHAPES {
            return Err(SvgError("shape count"));
        }
        if self.clip_rects.len() > self.shapes.len() {
            return Err(SvgError("clip rectangle count"));
        }
        let mut previous = None;
        for clip in &self.clip_rects {
            if previous.is_some_and(|index| index >= clip.shape) {
                return Err(SvgError("clip rectangle order or duplicate"));
            }
            let shape = self
                .shapes
                .get(clip.shape)
                .ok_or(SvgError("clip rectangle shape"))?;
            clip.validate_for_shape(shape.transform, self.viewport)?;
            previous = Some(clip.shape);
        }
        if self.opacity_groups.len() > self.shapes.len() {
            return Err(SvgError("opacity group count"));
        }
        let mut end = 0;
        for group in &self.opacity_groups {
            if group.first_shape < end
                || group.first_shape >= group.end_shape
                || group.end_shape > self.shapes.len()
                || !(0.0..=1.0).contains(&group.opacity)
            {
                return Err(SvgError("opacity group range or value"));
            }
            end = group.end_shape;
        }
        if self.gradients.len() > MAX_SVG_GRADIENTS {
            return Err(SvgError("linear gradient count"));
        }
        for gradient in &self.gradients {
            gradient.validate()?;
        }
        let mut references = vec![false; self.gradients.len()];
        for (shape, paint) in self.shapes.iter().flat_map(|shape| {
            [
                shape.fill.map(|fill| fill.paint),
                shape.stroke.map(|stroke| stroke.paint),
            ]
            .into_iter()
            .flatten()
            .map(move |paint| (shape, paint))
        }) {
            if let Some(index) = paint.gradient {
                let used = references
                    .get_mut(index)
                    .ok_or(SvgError("linear gradient reference"))?;
                if *used {
                    return Err(SvgError("shared linear gradient reference"));
                }
                *used = true;
                self.gradients[index].validate_for_shape(shape.transform, self.viewport)?;
            }
        }
        if references.contains(&false) {
            return Err(SvgError("unused linear gradient"));
        }
        let mut commands = 0usize;
        let mut dash_work = 0usize;
        for shape in &self.shapes {
            commands = commands.saturating_add(shape.path.len());
            if commands > MAX_SVG_COMMANDS {
                return Err(SvgError("path command count"));
            }
            shape.validate()?;
            dash_work = dash_work.saturating_add(shape.dash_work()?);
            if dash_work > MAX_SVG_DASH_WORK {
                return Err(SvgError("dash work limit"));
            }
        }
        Ok(())
    }
}

impl SvgShape {
    pub(crate) fn validate(&self) -> Result<(), SvgError> {
        if !self.transform.iter().all(|v| v.abs() <= MAX_COMPONENT) {
            return Err(SvgError("transform"));
        }
        let [a, b, c, d, e, f] = self.transform;
        if self.stroke.is_some_and(|stroke| {
            stroke.width > 0.0
                && stroke.cap == SvgCap::Square
                && stroke.dash.is_some_and(|dash| dash.has_zero_on_interval())
        }) {
            return Err(SvgError("zero-length square dash caps are unsupported"));
        }
        if self.fill.is_none() && self.stroke.is_none()
            || self.fill.is_some_and(|fill| !fill.paint.valid())
            || self.stroke.is_some_and(|stroke| {
                !stroke.paint.valid()
                    || stroke.dash.is_some_and(|dash| !dash.valid())
                    || !(0.0..=MAX_COMPONENT).contains(&stroke.width)
                    || !(1.0..=1000.0).contains(&stroke.miter_limit)
                    || stroke.width * stroke.miter_limit * (a.abs() + b.abs() + c.abs() + d.abs())
                        > MAX_TRANSFORMED
            })
        {
            return Err(SvgError("paint"));
        }
        if !matches!(self.path.first(), Some(SvgCommand::Move(_))) {
            return Err(SvgError("path without an initial move"));
        }
        let valid_point = |[x, y]: [f64; 2]| {
            x.abs() <= MAX_COMPONENT
                && y.abs() <= MAX_COMPONENT
                && (a * x + c * y + e).abs() <= MAX_TRANSFORMED
                && (b * x + d * y + f).abs() <= MAX_TRANSFORMED
        };
        for &command in &self.path {
            let valid = match command {
                SvgCommand::Move(p) | SvgCommand::Line(p) => valid_point(p),
                SvgCommand::Quad(p, q) => valid_point(p) && valid_point(q),
                SvgCommand::Cubic(p, q, r) => valid_point(p) && valid_point(q) && valid_point(r),
                SvgCommand::Close => true,
            };
            if !valid {
                return Err(SvgError("path coordinates"));
            }
        }
        self.dash_work()?;
        Ok(())
    }
}

#[cfg(test)]
mod dash_tests;
#[cfg(test)]
mod gradient_tests;

#[cfg(test)]
mod focal_tests;
#[cfg(test)]
mod opacity_tests;
#[cfg(test)]
mod radial_tests;
#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::{Clip, ClipSource, Group, Project, Time, Timeline};

    #[test]
    fn nested_artwork_sets_version_and_rejects_invalid_embedded_geometry() {
        let mut project = Project::default();
        let old_version = project.required_version();
        let fill = SvgFill {
            paint: SvgPaint {
                gradient: None,
                original: [255, 0, 0, 128],
                override_color: Some([0, 255, 0, 128]),
                opacity: 0.5,
            },
            even_odd: false,
        };
        let artwork = Arc::new(SvgArtwork {
            clip_rects: Vec::new(),
            gradients: Vec::new(),
            name: "Artwork".to_owned(),
            viewport: [32, 24],
            opacity_groups: Vec::new(),
            shapes: vec![SvgShape {
                path: vec![
                    SvgCommand::Move([2.0, 3.0]),
                    SvgCommand::Line([15.0, 4.0]),
                    SvgCommand::Line([4.0, 19.0]),
                    SvgCommand::Close,
                ],
                transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
                fill: Some(fill),
                stroke: None,
            }],
        });
        let duration = Time::from_millis(1000);
        let mut timeline = Timeline::with_tracks(1);
        timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    duration,
                    ClipSource::Svg(artwork.clone()),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        let group = Group::new(timeline);
        project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    duration,
                    ClipSource::Group(Box::new(group)),
                    Time::ZERO,
                    Some(duration),
                ),
            )
            .unwrap();
        let json = project.to_json(None).unwrap();
        assert_eq!(project.required_version(), 21);
        let saved: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(saved["version"], 21);
        let reopened = Project::from_json(&json, None).unwrap();
        assert!(
            reopened
                .timeline
                .clips_recursive()
                .iter()
                .any(|clip| matches!(&clip.source, ClipSource::Svg(value) if value == &artwork))
        );
        assert!(reopened.media.is_empty());
        let corrupted = json.replace("\"opacity\": 0.5", "\"opacity\": 2.0");
        assert_ne!(json, corrupted);
        assert!(
            Project::from_json(&corrupted, None)
                .unwrap_err()
                .to_string()
                .contains("SVG paint")
        );
        assert_eq!(Project::default().required_version(), old_version);
    }
}
