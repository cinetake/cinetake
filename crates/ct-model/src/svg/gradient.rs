//! Owned per-paint linear gradients. No resource lookups occur after import.
use super::{MAX_COMPONENT, SvgError};
use serde::{Deserialize, Serialize};

pub const MAX_SVG_GRADIENTS: usize = 1024;
pub const MAX_SVG_GRADIENT_STOPS: usize = 8;
/// Conservative point-focus subset, not an edge/outside-focus clamp.
pub const MAX_SVG_FOCAL_RATIO: f64 = 0.75;

/// SVG user-space linear-gradient behavior outside its authored axis.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SvgGradientSpread {
    #[default]
    Pad,
    Reflect,
    Repeat,
}
impl SvgGradientSpread {
    pub const fn is_pad(&self) -> bool {
        matches!(self, Self::Pad)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SvgLinearGradient {
    pub start: [f64; 2],
    pub end: [f64; 2],
    #[serde(default, skip_serializing_if = "SvgGradientSpread::is_pad")]
    pub spread: SvgGradientSpread,
    #[serde(deserialize_with = "deserialize_stops")]
    pub stops: Vec<SvgGradientStop>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum SvgGradient {
    Linear(SvgLinearGradient),
    Radial(SvgRadialGradient),
}
impl From<SvgLinearGradient> for SvgGradient {
    fn from(value: SvgLinearGradient) -> Self {
        Self::Linear(value)
    }
}
impl From<SvgRadialGradient> for SvgGradient {
    fn from(value: SvgRadialGradient) -> Self {
        Self::Radial(value)
    }
}
impl SvgGradient {
    pub fn stops(&self) -> &[SvgGradientStop] {
        match self {
            Self::Linear(v) => &v.stops,
            Self::Radial(v) => &v.stops,
        }
    }
    pub fn stops_mut(&mut self) -> &mut Vec<SvgGradientStop> {
        match self {
            Self::Linear(v) => &mut v.stops,
            Self::Radial(v) => &mut v.stops,
        }
    }
    pub fn spread(&self) -> SvgGradientSpread {
        match self {
            Self::Linear(v) => v.spread,
            Self::Radial(v) => v.spread,
        }
    }
    pub fn as_linear(&self) -> Option<&SvgLinearGradient> {
        match self {
            Self::Linear(v) => Some(v),
            Self::Radial(_) => None,
        }
    }
    pub fn as_radial(&self) -> Option<&SvgRadialGradient> {
        match self {
            Self::Radial(v) => Some(v),
            Self::Linear(_) => None,
        }
    }
    pub fn shader_basis(&self) -> Option<[f32; 6]> {
        match self {
            Self::Linear(v) => v.shader_basis(),
            Self::Radial(v) => v.shader_basis(),
        }
    }
    pub fn validate(&self) -> Result<(), SvgError> {
        match self {
            Self::Linear(v) => v.validate(),
            Self::Radial(v) => v.validate(),
        }
    }
    pub fn validate_for_shape(
        &self,
        transform: [f64; 6],
        viewport: [u32; 2],
    ) -> Result<(), SvgError> {
        match self {
            Self::Linear(v) => v.validate_for_shape(transform, viewport),
            Self::Radial(v) => v.validate_for_shape(transform, viewport),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SvgRadialGradient {
    pub center: [f64; 2],
    pub radius: f64,
    /// Optional authored point focus. Omission preserves the concentric format39.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_focal"
    )]
    pub focal: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "SvgGradientSpread::is_pad")]
    pub spread: SvgGradientSpread,
    #[serde(deserialize_with = "deserialize_stops")]
    pub stops: Vec<SvgGradientStop>,
}
// A present field must be an exact pair, never an explicit null. This helper
// does not validate geometry during decoding; the old parse/validate seam stays.
fn deserialize_focal<'de, D: serde::Deserializer<'de>>(
    de: D,
) -> Result<Option<[f64; 2]>, D::Error> {
    <[f64; 2]>::deserialize(de).map(Some)
}
impl SvgRadialGradient {
    /// Normalize in f64 before a single f32 conversion, then qualify the actual
    /// shader point as well as the original geometry. No projection or clamping.
    pub fn normalized_focal(&self) -> Option<[f32; 2]> {
        let Some(focal) = self.focal else {
            return Some([0.0, 0.0]);
        };
        if !self
            .center
            .iter()
            .chain(&focal)
            .all(|v| v.abs() <= MAX_COMPONENT)
            || !(0.0 < self.radius && self.radius <= MAX_COMPONENT)
        {
            return None;
        }
        let normalized = [
            (focal[0] - self.center[0]) / self.radius,
            (focal[1] - self.center[1]) / self.radius,
        ];
        if !normalized.iter().all(|v| v.is_finite())
            || normalized[0].hypot(normalized[1]) > MAX_SVG_FOCAL_RATIO
        {
            return None;
        }
        let actual = normalized.map(|v| v as f32);
        if !actual.iter().all(|v| v.is_finite())
            || f64::from(actual[0]).hypot(f64::from(actual[1])) > MAX_SVG_FOCAL_RATIO
        {
            return None;
        }
        // tiny-skia0.12 uses this exact f32 point length for two concentric
        // branches: new() at 1/32768, then create() at 1/4096. Refuse authored
        // off-center input entering either (including a nonzero rounded to zero).
        let actual_length = (actual[0] * actual[0] + actual[1] * actual[1]).sqrt();
        if actual_length > MAX_SVG_FOCAL_RATIO as f32
            || (focal != self.center && actual_length <= 1.0 / 4096.0)
        {
            return None;
        }
        Some(actual)
    }
    pub fn shader_basis(&self) -> Option<[f32; 6]> {
        self.normalized_focal()?;
        let [x, y] = self.center.map(|v| v as f32);
        let radius = self.radius as f32;
        (radius.is_finite() && radius > 0.0 && x.is_finite() && y.is_finite())
            .then_some([radius, 0.0, 0.0, radius, x, y])
    }
    pub fn validate(&self) -> Result<(), SvgError> {
        if self.normalized_focal().is_none() {
            return Err(SvgError("radial gradient focal point"));
        }
        if !self.center.iter().all(|v| v.abs() <= MAX_COMPONENT)
            || !(0.0 < self.radius && self.radius <= MAX_COMPONENT)
            || self.shader_basis().is_none()
        {
            return Err(SvgError("radial gradient circle"));
        }
        validate_stops(&self.stops, true)
    }
    pub fn validate_for_shape(
        &self,
        transform: [f64; 6],
        viewport: [u32; 2],
    ) -> Result<(), SvgError> {
        self.validate()?;
        validate_basis(|| self.shader_basis(), transform, viewport, true)
    }
}

impl<'de> Deserialize<'de> for SvgGradient {
    fn deserialize<D: serde::Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        struct Stops(Vec<SvgGradientStop>);
        impl<'de> Deserialize<'de> for Stops {
            fn deserialize<D: serde::Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
                deserialize_stops(de).map(Self)
            }
        }
        struct Gradient;
        impl<'de> serde::de::Visitor<'de> for Gradient {
            type Value = SvgGradient;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a bounded linear or point-focus radial SVG gradient")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<Self::Value, A::Error> {
                use serde::de::Error;
                let (mut start, mut end, mut center, mut radius, mut focal, mut spread, mut stops) =
                    (None, None, None, None, None, None, None);
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "start" => {
                            if start.is_some() {
                                return Err(A::Error::duplicate_field("start"));
                            }
                            if center.is_some() || radius.is_some() || focal.is_some() {
                                return Err(A::Error::custom("mixed SVG gradient geometry"));
                            }
                            start = Some(map.next_value::<[f64; 2]>()?);
                        }
                        "end" => {
                            if end.is_some() {
                                return Err(A::Error::duplicate_field("end"));
                            }
                            if center.is_some() || radius.is_some() || focal.is_some() {
                                return Err(A::Error::custom("mixed SVG gradient geometry"));
                            }
                            end = Some(map.next_value::<[f64; 2]>()?);
                        }
                        "center" => {
                            if center.is_some() {
                                return Err(A::Error::duplicate_field("center"));
                            }
                            if start.is_some() || end.is_some() {
                                return Err(A::Error::custom("mixed SVG gradient geometry"));
                            }
                            center = Some(map.next_value::<[f64; 2]>()?);
                        }
                        "radius" => {
                            if radius.is_some() {
                                return Err(A::Error::duplicate_field("radius"));
                            }
                            if start.is_some() || end.is_some() {
                                return Err(A::Error::custom("mixed SVG gradient geometry"));
                            }
                            radius = Some(map.next_value::<f64>()?);
                        }
                        "focal" => {
                            if focal.is_some() {
                                return Err(A::Error::duplicate_field("focal"));
                            }
                            if start.is_some() || end.is_some() {
                                return Err(A::Error::custom("mixed SVG gradient geometry"));
                            }
                            focal = Some(map.next_value::<[f64; 2]>()?);
                        }
                        "spread" => {
                            if spread.is_some() {
                                return Err(A::Error::duplicate_field("spread"));
                            }
                            spread = Some(map.next_value::<SvgGradientSpread>()?);
                        }
                        "stops" => {
                            if stops.is_some() {
                                return Err(A::Error::duplicate_field("stops"));
                            }
                            stops = Some(map.next_value::<Stops>()?.0);
                        }
                        _ => {
                            return Err(A::Error::unknown_field(
                                &key,
                                &[
                                    "start", "end", "center", "radius", "focal", "spread", "stops",
                                ],
                            ));
                        }
                    }
                }
                let spread = spread.unwrap_or_default();
                let stops = stops.ok_or_else(|| A::Error::missing_field("stops"))?;
                if center.is_some() || radius.is_some() || focal.is_some() {
                    Ok(SvgGradient::Radial(SvgRadialGradient {
                        center: center.ok_or_else(|| A::Error::missing_field("center"))?,
                        radius: radius.ok_or_else(|| A::Error::missing_field("radius"))?,
                        focal,
                        spread,
                        stops,
                    }))
                } else {
                    Ok(SvgGradient::Linear(SvgLinearGradient {
                        start: start.ok_or_else(|| A::Error::missing_field("start"))?,
                        end: end.ok_or_else(|| A::Error::missing_field("end"))?,
                        spread,
                        stops,
                    }))
                }
            }
        }
        de.deserialize_map(Gradient)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SvgGradientStop {
    pub offset: f64,
    pub original: [u8; 4],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub override_color: Option<[u8; 4]>,
    /// Authored stop alpha, independent of the opaque RGB override. None means1.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_stop_opacity"
    )]
    pub opacity: Option<f64>,
}

fn deserialize_stop_opacity<'de, D: serde::Deserializer<'de>>(
    de: D,
) -> Result<Option<f64>, D::Error> {
    use serde::de::Error;
    let value = f64::deserialize(de)?;
    if !value.is_finite() {
        return Err(D::Error::custom("nonfinite SVG gradient stop opacity"));
    }
    Ok(Some(value))
}

impl SvgGradientStop {
    pub fn color(&self) -> [u8; 4] {
        self.override_color.unwrap_or(self.original)
    }
}

impl SvgLinearGradient {
    /// Maps UnitX to the authored f32 axis. Its irrelevant perpendicular axis
    /// uses an existing component-sized basis, avoiding short-axis fallbacks.
    pub fn shader_basis(&self) -> Option<[f32; 6]> {
        let [x, y] = self.start.map(|v| v as f32);
        let [ex, ey] = self.end.map(|v| v as f32);
        let dx = ex - x;
        let dy = ey - y;
        let length = f64::from(dx).hypot(f64::from(dy));
        if !length.is_finite() || length == 0.0 {
            return None;
        }
        let basis = [
            dx,
            dy,
            (-f64::from(dy) / length * MAX_COMPONENT) as f32,
            (f64::from(dx) / length * MAX_COMPONENT) as f32,
            x,
            y,
        ];
        basis.iter().all(|v| v.is_finite()).then_some(basis)
    }

    /// The opt-in gradient path must survive the raster's f32 affine inverse,
    /// including the smallest possible 1x1 raster of this bounded viewport.
    /// Old solid paints retain their existing degenerate-transform semantics.
    pub fn validate_for_shape(
        &self,
        transform: [f64; 6],
        viewport: [u32; 2],
    ) -> Result<(), SvgError> {
        self.validate()?;
        validate_basis(|| self.shader_basis(), transform, viewport, false)
    }

    pub fn validate(&self) -> Result<(), SvgError> {
        if !self
            .start
            .iter()
            .chain(&self.end)
            .all(|v| v.abs() <= MAX_COMPONENT)
            || (self.end[0] - self.start[0]).hypot(self.end[1] - self.start[1]) < 1.0e-6
            || self.start.map(|v| v as f32) == self.end.map(|v| v as f32)
        {
            return Err(SvgError("linear gradient axis"));
        }
        validate_stops(&self.stops, false)
    }
}

fn gradient_error(radial: bool, linear: &'static str, circle: &'static str) -> SvgError {
    SvgError(if radial { circle } else { linear })
}

fn validate_basis(
    basis: impl FnOnce() -> Option<[f32; 6]>,
    transform: [f64; 6],
    viewport: [u32; 2],
    radial: bool,
) -> Result<(), SvgError> {
    if !transform.iter().all(|v| v.abs() <= MAX_COMPONENT)
        || viewport
            .iter()
            .any(|v| !(1..=super::MAX_SVG_VIEWPORT).contains(v))
    {
        return Err(gradient_error(
            radial,
            "linear gradient transform",
            "radial gradient transform",
        ));
    }
    let [a, b, c, d, e, f] = basis().ok_or(gradient_error(
        radial,
        "linear gradient shader axis",
        "radial gradient shader axis",
    ))?;
    let [g, h, i, j, k, l] = transform.map(|v| v as f32);
    // Qualify the shape before the ill-scaled gradient basis can leave a
    // rounding residual in a singular/near-parallel shape's determinant.
    let shape_cross = (f64::from(g) * f64::from(j)).abs() + (f64::from(h) * f64::from(i)).abs();
    let shape_determinant = f64::from(g) * f64::from(j) - f64::from(h) * f64::from(i);
    if shape_determinant.abs() <= 1.0e-5 * shape_cross {
        return Err(gradient_error(
            radial,
            "ill-conditioned linear gradient shape transform",
            "ill-conditioned radial gradient shape transform",
        ));
    }
    // Same f64 multiply/add then f32 coefficient rounding as the pinned
    // tiny-skia-path0.12 affine concatenation; translation adds last.
    let sum = |a: f32, b: f32, c: f32, d: f32| {
        (f64::from(a) * f64::from(b) + f64::from(c) * f64::from(d)) as f32
    };
    let matrix = [
        sum(g, a, i, b),
        sum(h, a, j, b),
        sum(g, c, i, d),
        sum(h, c, j, d),
        sum(g, e, i, f) + k,
        sum(h, e, j, f) + l,
    ];
    if !matrix.iter().all(|v| v.is_finite()) {
        return Err(gradient_error(
            radial,
            "linear gradient shader transform",
            "radial gradient shader transform",
        ));
    }
    let [a, b, c, d, _, _] = matrix.map(f64::from);
    let cross_sum = (a * d).abs() + (b * c).abs();
    let determinant = a * d - b * c;
    // tiny-skia-path's general inverse threshold is (1/4096)^3. Keep
    // 16x absolute slack for row scaling/rounding plus a relative margin;
    // a 1e-6 axis at identity still passes at the maximum8192 viewport.
    let floor = 16.0 / (4096.0_f64.powi(3)) * f64::from(viewport[0]) * f64::from(viewport[1]);
    if determinant.abs() <= floor || determinant.abs() <= 1.0e-5 * cross_sum {
        return Err(gradient_error(
            radial,
            "ill-conditioned linear gradient transform",
            "ill-conditioned radial gradient transform",
        ));
    }
    // The actual draw repeats its native inverse check. Here finite inverse
    // coefficients/translations are established at the four extreme raster
    // row scales; dimensions and admitted relative margin bound the interior.
    for width in [1, super::MAX_SVG_VIEWPORT] {
        for height in [1, super::MAX_SVG_VIEWPORT] {
            let sx = width as f32 / viewport[0] as f32;
            let sy = height as f32 / viewport[1] as f32;
            let [a, b, c, d, e, f] = [
                matrix[0] * sx,
                matrix[1] * sy,
                matrix[2] * sx,
                matrix[3] * sy,
                matrix[4] * sx,
                matrix[5] * sy,
            ]
            .map(f64::from);
            let det = a * d - b * c;
            if ![
                d / det,
                -b / det,
                -c / det,
                a / det,
                (c * f - d * e) / det,
                (b * e - a * f) / det,
            ]
            .iter()
            .all(|v| (*v as f32).is_finite())
            {
                return Err(gradient_error(
                    radial,
                    "linear gradient inverse",
                    "radial gradient inverse",
                ));
            }
        }
    }
    Ok(())
}

fn validate_stops(stops: &[SvgGradientStop], radial: bool) -> Result<(), SvgError> {
    if !(2..=MAX_SVG_GRADIENT_STOPS).contains(&stops.len())
        || stops.first().is_none_or(|stop| stop.offset != 0.0)
        || stops.last().is_none_or(|stop| stop.offset != 1.0)
    {
        return Err(gradient_error(
            radial,
            "linear gradient stop count or endpoints",
            "radial gradient stop count or endpoints",
        ));
    }
    let mut previous = None;
    for stop in stops {
        if !(0.0..=1.0).contains(&stop.offset)
            || previous
                .is_some_and(|offset| offset >= stop.offset || offset as f32 >= stop.offset as f32)
            || stop.original[3] != 255
            || stop.override_color.is_some_and(|color| color[3] != 255)
            || stop
                .opacity
                .is_some_and(|value| !value.is_finite() || !(0.0..=1.0).contains(&value))
        {
            return Err(gradient_error(
                radial,
                "linear gradient stop",
                "radial gradient stop",
            ));
        }
        previous = Some(stop.offset);
    }
    Ok(())
}

pub(super) fn deserialize_gradients<'de, D: serde::Deserializer<'de>>(
    de: D,
) -> Result<Vec<SvgGradient>, D::Error> {
    bounded_entries::<D, SvgGradient, MAX_SVG_GRADIENTS>(de)
}
fn deserialize_stops<'de, D: serde::Deserializer<'de>>(
    de: D,
) -> Result<Vec<SvgGradientStop>, D::Error> {
    bounded_entries::<D, SvgGradientStop, MAX_SVG_GRADIENT_STOPS>(de)
}
fn bounded_entries<'de, D, T, const LIMIT: usize>(de: D) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct Entries<T, const LIMIT: usize>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>, const LIMIT: usize> serde::de::Visitor<'de> for Entries<T, LIMIT> {
        type Value = Vec<T>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "at most {LIMIT} SVG gradient entries")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> Result<Self::Value, A::Error> {
            use serde::de::Error;
            if seq.size_hint().is_some_and(|n| n > LIMIT) {
                return Err(A::Error::custom("SVG gradient entry count"));
            }
            let mut entries = Vec::with_capacity(seq.size_hint().unwrap_or(0).min(LIMIT));
            while entries.len() < LIMIT {
                match seq.next_element::<T>()? {
                    Some(entry) => entries.push(entry),
                    None => return Ok(entries),
                }
            }
            if seq.next_element::<serde::de::IgnoredAny>()?.is_some() {
                return Err(A::Error::custom("SVG gradient entry count"));
            }
            Ok(entries)
        }
    }
    de.deserialize_seq(Entries::<T, LIMIT>(std::marker::PhantomData))
}

#[cfg(test)]
#[path = "stop_opacity_tests.rs"]
mod stop_opacity_tests;
