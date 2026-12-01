//! Embedded, self-contained 2D vector animation. The importer normalizes the
//! accepted Lottie subset before persistence; the renderer never reads raw JSON.
use serde::{Deserialize, Serialize};

use crate::svg::{MAX_SVG_COMMANDS, MAX_SVG_NAME, MAX_SVG_VIEWPORT, SvgShape};
use crate::{Clip, ClipSource, FrameRate, Time};

pub const MAX_LOTTIE_LAYERS: usize = 32;
pub const MAX_LOTTIE_SHAPES: usize = 256;
pub const MAX_LOTTIE_KEYS: usize = 4096;
pub const MAX_DIRECT_ANIMATED_GROUPS: usize = 2;
const MAX_FRAME: f64 = 1_000_000.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LottieArtwork {
    pub name: String,
    pub viewport: [u32; 2],
    pub frame_rate: FrameRate,
    pub in_frame: i32,
    pub out_frame: i32,
    /// Back to front, with each layer's geometry in the same order.
    pub layers: Vec<LottieLayer>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LottieLayer {
    pub in_frame: f64,
    pub out_frame: f64,
    pub transform: LottieTransform,
    /// Percent applied once to the composited layer, not to individual paints.
    #[serde(default = "opaque_layer", skip_serializing_if = "is_opaque_layer")]
    pub opacity: LottieTrack<f64>,
    pub shapes: Vec<SvgShape>,
    /// Authored solid RGB animation for existing per-layer paint slots. Runtime
    /// paint overrides remain on the shape and take precedence over these keys.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paint_tracks: Vec<LottiePaintTrack>,
    /// Authored per-paint percent opacity, independent of chosen RGBA colors.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paint_opacity_tracks: Vec<LottiePaintOpacityTrack>,
    /// Disjoint back-to-front shape ranges composited once at their opacity.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub opacity_groups: Vec<LottieOpacityGroup>,
    /// Ordered, disjoint shape ranges of direct animated groups.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transform_groups: Vec<LottieTransformGroup>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LottieOpacityGroup {
    pub first_shape: usize,
    pub end_shape: usize,
    /// Base percentage applied after child compositing; a track replaces it.
    pub opacity: f64,
    /// Optional authored percent track; the normalized static base must be100.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity_track: Option<LottieTrack<f64>>,
}

impl LottieOpacityGroup {
    pub fn opacity_at(&self, frame: f64) -> Option<f64> {
        if !frame.is_finite() {
            return None;
        }
        let value = match &self.opacity_track {
            Some(track) => track.at(frame, |a, b, t| a + (b - a) * t)?,
            None => self.opacity,
        };
        (0.0..=100.0).contains(&value).then_some(value / 100.0)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LottieTransformGroup {
    pub first_shape: usize,
    pub end_shape: usize,
    /// Applied before each shape's already-flattened static descendant matrix.
    pub transform: LottieTransform,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LottiePaintTrack {
    pub shape: usize,
    pub stroke: bool,
    pub color: LottieTrack<[f64; 3]>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LottiePaintOpacityTrack {
    pub shape: usize,
    pub stroke: bool,
    pub opacity: LottieTrack<f64>,
}

fn opaque_layer() -> LottieTrack<f64> {
    LottieTrack::Static(100.0)
}

fn is_opaque_layer(opacity: &LottieTrack<f64>) -> bool {
    matches!(opacity, LottieTrack::Static(value) if *value == 100.0)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LottieTransform {
    pub anchor: [f64; 2],
    pub position: LottieTrack<[f64; 2]>,
    /// Percent, including negative values for a mirrored axis.
    pub scale: LottieTrack<[f64; 2]>,
    pub rotation: LottieTrack<f64>,
}

impl Default for LottieTransform {
    fn default() -> Self {
        Self {
            anchor: [0.0; 2],
            position: LottieTrack::Static([0.0; 2]),
            scale: LottieTrack::Static([100.0; 2]),
            rotation: LottieTrack::Static(0.0),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum LottieTrack<T> {
    Static(T),
    Keyframes(Vec<LottieKey<T>>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LottieKey<T> {
    pub frame: f64,
    pub value: T,
    /// Interpolation from this keyframe to the following one.
    pub easing: LottieEase,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum LottieEase {
    Linear,
    Hold,
    Cubic { out: [f64; 2], input: [f64; 2] },
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("invalid embedded Lottie {0}")]
pub struct LottieError(&'static str);

impl LottieArtwork {
    pub fn uses_dashes(&self) -> bool {
        self.layers
            .iter()
            .flat_map(|layer| &layer.shapes)
            .any(|shape| shape.stroke.is_some_and(|stroke| stroke.dash.is_some()))
    }
    pub fn uses_group_opacity(&self) -> bool {
        self.layers
            .iter()
            .any(|layer| !layer.opacity_groups.is_empty())
    }

    pub fn uses_animated_group_opacity(&self) -> bool {
        self.layers.iter().any(|layer| {
            layer
                .opacity_groups
                .iter()
                .any(|group| group.opacity_track.is_some())
        })
    }

    /// The same direct shape range has both authored motion and animated opacity.
    pub fn uses_combined_group_animation(&self) -> bool {
        self.layers.iter().any(|layer| {
            layer.transform_groups.iter().any(|motion| {
                layer.opacity_groups.iter().any(|opacity| {
                    opacity.opacity_track.is_some()
                        && opacity.first_shape == motion.first_shape
                        && opacity.end_shape == motion.end_shape
                })
            })
        })
    }

    pub fn uses_sibling_group_animation(&self) -> bool {
        self.layers
            .iter()
            .any(LottieLayer::uses_sibling_group_animation)
    }

    pub fn uses_group_motion(&self) -> bool {
        self.layers
            .iter()
            .any(|layer| !layer.transform_groups.is_empty())
    }

    pub fn uses_paint_opacity(&self) -> bool {
        self.layers
            .iter()
            .any(|layer| !layer.paint_opacity_tracks.is_empty())
    }

    pub fn uses_paint_animation(&self) -> bool {
        self.layers
            .iter()
            .any(|layer| !layer.paint_tracks.is_empty())
    }

    /// Extended persisted state includes authored keys even when all equal 100.
    pub fn uses_layer_opacity(&self) -> bool {
        self.layers
            .iter()
            .any(|layer| !is_opaque_layer(&layer.opacity))
    }

    fn frames(&self) -> Option<i64> {
        let count = i64::from(self.out_frame) - i64::from(self.in_frame);
        let FrameRate { num, den } = self.frame_rate;
        (f64::from(self.in_frame).abs() <= MAX_FRAME
            && f64::from(self.out_frame).abs() <= MAX_FRAME
            && count > 0
            && (1..=1_000_000).contains(&den)
            && num >= den
            && num <= 120 * den
            && count * i64::from(den) <= 120 * i64::from(num))
        .then_some(count)
    }

    pub fn duration(&self) -> Time {
        self.frames()
            .map_or(Time::ZERO, |count| self.frame_rate.time_of_frame(count))
    }

    /// Absolute authored frame. Output frames between two source-frame starts
    /// hold the earlier sample. Transitions past an edge hold the edge sample.
    pub fn frame_at(&self, time: Time) -> Option<i32> {
        let count = self.frames()?;
        let rate = self.frame_rate;
        let time = time.clamp(Time::ZERO, rate.time_of_frame(count) - Time(1));
        let mut index = rate.frame_at(time);
        // frame_at uses the exact rational, while project ticks round each frame
        // boundary to the nearest tick. Honor that rounded boundary when earlier.
        if rate.time_of_frame(index + 1) <= time {
            index += 1;
        }
        Some(self.in_frame + index.clamp(0, count - 1) as i32)
    }

    pub fn validate(&self) -> Result<(), LottieError> {
        if self.name.trim().is_empty()
            || self.name.len() > MAX_SVG_NAME
            || self.name.chars().any(char::is_control)
        {
            return Err(LottieError("name"));
        }
        if self
            .viewport
            .iter()
            .any(|&value| !(1..=MAX_SVG_VIEWPORT).contains(&value))
        {
            return Err(LottieError("viewport"));
        }
        if self.frames().is_none() {
            return Err(LottieError("frame interval or rate"));
        }
        if self.layers.is_empty() || self.layers.len() > MAX_LOTTIE_LAYERS {
            return Err(LottieError("layer count"));
        }
        let (mut shapes, mut commands, mut keys) = (0usize, 0usize, 0usize);
        let mut dash_work = 0usize;
        for layer in &self.layers {
            if layer.in_frame.abs() > MAX_FRAME
                || layer.out_frame.abs() > MAX_FRAME
                || layer.in_frame.partial_cmp(&layer.out_frame) != Some(std::cmp::Ordering::Less)
            {
                return Err(LottieError("layer frame interval"));
            }
            layer.transform.validate(&mut keys)?;
            layer
                .opacity
                .validate(&mut keys, |value| (0.0..=100.0).contains(&value))?;
            shapes = shapes.saturating_add(layer.shapes.len());
            if layer.shapes.is_empty() || shapes > MAX_LOTTIE_SHAPES {
                return Err(LottieError("shape count"));
            }
            for shape in &layer.shapes {
                if shape.fill.is_some_and(|fill| fill.paint.gradient.is_some())
                    || shape
                        .stroke
                        .is_some_and(|stroke| stroke.paint.gradient.is_some())
                {
                    return Err(LottieError("gradient paint is unsupported"));
                }
                commands = commands.saturating_add(shape.path.len());
                if commands > MAX_SVG_COMMANDS {
                    return Err(LottieError("path command count"));
                }
                shape.validate().map_err(|_| LottieError("path or paint"))?;
                dash_work = dash_work.saturating_add(
                    shape
                        .dash_work()
                        .map_err(|_| LottieError("dash work limit"))?,
                );
                if dash_work > crate::svg::MAX_SVG_DASH_WORK {
                    return Err(LottieError("dash work limit"));
                }
            }
            if layer.opacity_groups.len() > layer.shapes.len() {
                return Err(LottieError("opacity group count"));
            }
            let mut animated_groups = layer.transform_groups.len();
            if animated_groups > MAX_DIRECT_ANIMATED_GROUPS {
                return Err(LottieError("animated group count"));
            }
            let mut end = 0;
            for group in &layer.opacity_groups {
                if group.first_shape < end
                    || group.first_shape >= group.end_shape
                    || group.end_shape > layer.shapes.len()
                    || !(0.0..=100.0).contains(&group.opacity)
                {
                    return Err(LottieError("opacity group range or value"));
                }
                if let Some(track) = &group.opacity_track {
                    if !layer.transform_groups.iter().any(|motion| {
                        motion.first_shape == group.first_shape
                            && motion.end_shape == group.end_shape
                    }) {
                        animated_groups += 1;
                    }
                    if animated_groups > MAX_DIRECT_ANIMATED_GROUPS
                        || group.opacity != 100.0
                        || !matches!(track, LottieTrack::Keyframes(_))
                    {
                        return Err(LottieError("animated group opacity count or base"));
                    }
                    track.validate(&mut keys, |value| (0.0..=100.0).contains(&value))?;
                }
                end = group.end_shape;
            }
            let mut end = 0;
            // Animated peers can share an exact range, or have disjoint ranges.
            // A moving opaque group can still carry static translucent children.
            for group in &layer.transform_groups {
                if group.first_shape < end
                    || group.first_shape >= group.end_shape
                    || group.end_shape > layer.shapes.len()
                    || !group.transform.is_animated()
                    || layer.opacity_groups.iter().any(|opacity| {
                        let overlaps = opacity.first_shape < group.end_shape
                            && group.first_shape < opacity.end_shape;
                        overlaps
                            && if opacity.opacity_track.is_some() {
                                opacity.first_shape != group.first_shape
                                    || opacity.end_shape != group.end_shape
                            } else {
                                opacity.first_shape < group.first_shape
                                    || opacity.end_shape > group.end_shape
                            }
                    })
                {
                    return Err(LottieError("animated group range or transform"));
                }
                group.transform.validate(&mut keys)?;
                end = group.end_shape;
            }
            if layer.paint_tracks.len() > layer.shapes.len() * 2 {
                return Err(LottieError("paint track count"));
            }
            let mut slots = std::collections::BTreeSet::new();
            for track in &layer.paint_tracks {
                let shape = layer
                    .shapes
                    .get(track.shape)
                    .ok_or(LottieError("paint track shape"))?;
                if !slots.insert((track.shape, track.stroke))
                    || if track.stroke {
                        shape.stroke.is_none()
                    } else {
                        shape.fill.is_none()
                    }
                {
                    return Err(LottieError("paint track slot"));
                }
                if !matches!(track.color, LottieTrack::Keyframes(_)) {
                    return Err(LottieError("paint track must be animated"));
                }
                track.color.validate(&mut keys, |value| {
                    value.iter().all(|channel| (0.0..=1.0).contains(channel))
                })?;
            }
            if layer.paint_opacity_tracks.len() > layer.shapes.len() * 2 {
                return Err(LottieError("paint opacity track count"));
            }
            let mut opacity_slots = std::collections::BTreeSet::new();
            for track in &layer.paint_opacity_tracks {
                let shape = layer
                    .shapes
                    .get(track.shape)
                    .ok_or(LottieError("paint opacity track shape"))?;
                let paint = if track.stroke {
                    shape.stroke.map(|stroke| stroke.paint)
                } else {
                    shape.fill.map(|fill| fill.paint)
                }
                .ok_or(LottieError("paint opacity track slot"))?;
                if !opacity_slots.insert((track.shape, track.stroke))
                    || paint.opacity != 1.0
                    || !matches!(track.opacity, LottieTrack::Keyframes(_))
                {
                    return Err(LottieError("paint opacity track slot or base"));
                }
                track
                    .opacity
                    .validate(&mut keys, |value| (0.0..=100.0).contains(&value))?;
            }
        }
        Ok(())
    }
}

impl LottieLayer {
    /// Motion and opacity authored on the same shape range are one group.
    pub fn uses_sibling_group_animation(&self) -> bool {
        let mut animated_opacity = self
            .opacity_groups
            .iter()
            .filter(|group| group.opacity_track.is_some());
        match self.transform_groups.as_slice() {
            [] => animated_opacity.nth(1).is_some(),
            [motion] => animated_opacity.any(|group| {
                group.first_shape != motion.first_shape || group.end_shape != motion.end_shape
            }),
            _ => true,
        }
    }

    /// Sample a solid paint at an absolute authored frame. RGB overrides freeze
    /// the chosen color until Reset; opacity keeps its authored source-frame track.
    pub fn paint_at(&self, shape: usize, stroke: bool, frame: f64) -> Option<crate::svg::SvgPaint> {
        if !frame.is_finite() {
            return None;
        }
        let shape_value = self.shapes.get(shape)?;
        let mut paint = if stroke {
            shape_value.stroke?.paint
        } else {
            shape_value.fill?.paint
        };
        if paint.override_color.is_none()
            && let Some(track) = self
                .paint_tracks
                .iter()
                .find(|track| track.shape == shape && track.stroke == stroke)
        {
            let value = track.color.at(frame, |a, b, t| {
                std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
            })?;
            if !value.iter().all(|channel| (0.0..=1.0).contains(channel)) {
                return None;
            }
            let [r, g, b] = value.map(|channel| (channel * 255.0).round() as u8);
            paint.original = [r, g, b, paint.original[3]];
        }
        if let Some(track) = self
            .paint_opacity_tracks
            .iter()
            .find(|track| track.shape == shape && track.stroke == stroke)
        {
            // Imported animated paints have a unit static base. Replace that
            // base, rather than multiplying the first key twice. RGBA override
            // alpha is still applied separately by the shared SVG renderer.
            let value = track.opacity.at(frame, |a, b, t| a + (b - a) * t)?;
            if !(0.0..=100.0).contains(&value) {
                return None;
            }
            paint.opacity = (value / 100.0) as f32;
        }
        Some(paint)
    }

    /// Unit opacity at an absolute authored frame, using the transform track's
    /// temporal interpolation. The caller chooses the shared source-frame grid.
    pub fn opacity_at(&self, frame: f64) -> Option<f64> {
        self.opacity
            .at(frame, |a, b, progress| a + (b - a) * progress)
            .filter(|value| (0.0..=100.0).contains(value))
            .map(|value| value / 100.0)
    }
}

impl LottieTransform {
    fn is_animated(&self) -> bool {
        matches!(self.position, LottieTrack::Keyframes(_))
            || matches!(self.scale, LottieTrack::Keyframes(_))
            || matches!(self.rotation, LottieTrack::Keyframes(_))
    }

    fn validate(&self, keys: &mut usize) -> Result<(), LottieError> {
        let vector = |value: [f64; 2], max| value.iter().all(|v| v.abs() <= max);
        if !vector(self.anchor, 100_000.0) {
            return Err(LottieError("anchor"));
        }
        self.position.validate(keys, |v| vector(v, 100_000.0))?;
        self.scale.validate(keys, |v| vector(v, 1600.0))?;
        self.rotation.validate(keys, |v| v.abs() <= 10_000.0)
    }

    /// SVG-style affine coefficients for T(position) · R · S · T(-anchor).
    pub fn matrix_at(&self, frame: f64) -> Option<[f64; 6]> {
        let lerp = |a: f64, b: f64, t: f64| a + (b - a) * t;
        let vector = |[x, y]: [f64; 2], [u, v]: [f64; 2], t| [lerp(x, u, t), lerp(y, v, t)];
        let [x, y] = self.position.at(frame, vector)?;
        let [sx, sy] = self.scale.at(frame, vector)?.map(|v| v / 100.0);
        let (sin, cos) = self.rotation.at(frame, lerp)?.to_radians().sin_cos();
        let (a, b, c, d) = (sx * cos, sx * sin, -sy * sin, sy * cos);
        let [ax, ay] = self.anchor;
        Some([a, b, c, d, x - a * ax - c * ay, y - b * ax - d * ay])
    }
}

impl<T: Copy> LottieTrack<T> {
    fn validate(&self, count: &mut usize, value: impl Fn(T) -> bool) -> Result<(), LottieError> {
        match self {
            Self::Static(v) if value(*v) => Ok(()),
            Self::Static(_) => Err(LottieError("transform value")),
            Self::Keyframes(keys) => {
                *count = count.saturating_add(keys.len());
                if keys.is_empty() || *count > MAX_LOTTIE_KEYS {
                    return Err(LottieError("keyframe count"));
                }
                let mut last = f64::NEG_INFINITY;
                for key in keys {
                    if !(key.frame.abs() <= MAX_FRAME
                        && key.frame > last
                        && value(key.value)
                        && key.easing.valid())
                    {
                        return Err(LottieError("keyframe"));
                    }
                    last = key.frame;
                }
                Ok(())
            }
        }
    }

    fn at(&self, frame: f64, lerp: impl FnOnce(T, T, f64) -> T) -> Option<T> {
        match self {
            Self::Static(v) => Some(*v),
            Self::Keyframes(keys) => {
                let after = keys.partition_point(|key| key.frame <= frame);
                let a = keys.get(after.saturating_sub(1))?;
                let Some(b) = keys.get(after).filter(|_| after > 0) else {
                    return Some(a.value);
                };
                let progress = (frame - a.frame) / (b.frame - a.frame);
                Some(lerp(a.value, b.value, a.easing.map(progress)))
            }
        }
    }
}

impl LottieEase {
    fn valid(self) -> bool {
        match self {
            Self::Cubic { out, input } => out
                .into_iter()
                .chain(input)
                .all(|v| (0.0..=1.0).contains(&v)),
            _ => true,
        }
    }

    fn map(self, x: f64) -> f64 {
        match self {
            Self::Linear => x,
            Self::Hold => 0.0,
            Self::Cubic { out, input } if x > 0.0 && x < 1.0 => {
                let curve = |t: f64, p: f64, q: f64| {
                    let u = 1.0 - t;
                    3.0 * u * u * t * p + 3.0 * u * t * t * q + t * t * t
                };
                let (mut lo, mut hi) = (0.0, 1.0);
                for _ in 0..32 {
                    let mid = (lo + hi) * 0.5;
                    if curve(mid, out[0], input[0]) < x {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                curve((lo + hi) * 0.5, out[1], input[1])
            }
            Self::Cubic { .. } => x,
        }
    }
}

impl Clip {
    pub(crate) fn validate_lottie(&self) -> Result<(), String> {
        let ClipSource::Lottie(artwork) = &self.source else {
            return Ok(());
        };
        artwork.validate().map_err(|error| error.to_string())?;
        let len = artwork.duration();
        if self.source_len != Some(len)
            || self.source_in < Time::ZERO
            || self.source_in >= len
            || self.duration < crate::timeline::MIN_CLIP_DURATION
            || self
                .speed
                .max_timeline_len(len - self.source_in)
                .is_some_and(|max| self.duration > max)
        {
            return Err("Lottie clip reads outside its embedded animation".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod group_motion_tests;
#[cfg(test)]
mod group_opacity_tests;
#[cfg(test)]
mod opacity_tests;
#[cfg(test)]
mod paint_opacity_tests;
#[cfg(test)]
mod paint_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounded_source_frame_boundaries_use_authored_offset_and_hold_the_edges() {
        let frame_rate = FrameRate::new(30_001, 1000);
        let artwork = LottieArtwork {
            name: "Timing fixture".into(),
            viewport: [32, 24],
            frame_rate,
            in_frame: -5,
            out_frame: 7,
            layers: vec![],
        };
        assert_eq!(artwork.frame_at(Time(-1)), Some(-5));
        assert_eq!(artwork.frame_at(artwork.duration()), Some(6));
        for frame in 1..12 {
            let edge = frame_rate.time_of_frame(frame);
            assert_eq!(artwork.frame_at(edge - Time(1)), Some(frame as i32 - 6));
            assert_eq!(artwork.frame_at(edge), Some(frame as i32 - 5));
        }
    }
}
