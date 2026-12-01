//! Bounded authored dash state. Keeping it Copy preserves solid-stroke callers.
use super::{SvgCommand, SvgError, SvgShape};
use serde::{Deserialize, Serialize};

pub const MAX_SVG_DASH_WORK: usize = 65_536;
const MAX_LENGTHS: usize = 32;
const MAX_VALUE: f64 = 1_000_000.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Wire", into = "Wire")]
pub struct SvgDash {
    lengths: [f64; MAX_LENGTHS],
    count: u8,
    offset: f64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    #[serde(deserialize_with = "bounded_lengths")]
    lengths: Vec<f64>,
    #[serde(default, skip_serializing_if = "zero")]
    offset: f64,
}
fn zero(value: &f64) -> bool {
    *value == 0.0
}

fn bounded_lengths<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Vec<f64>, D::Error> {
    struct Lengths;
    impl<'de> serde::de::Visitor<'de> for Lengths {
        type Value = Vec<f64>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("at most 32 finite SVG dash lengths")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> Result<Self::Value, A::Error> {
            use serde::de::Error;
            if seq.size_hint().is_some_and(|size| size > MAX_LENGTHS) {
                return Err(A::Error::custom("SVG dash length count"));
            }
            let mut values = Vec::with_capacity(seq.size_hint().unwrap_or(0).min(MAX_LENGTHS));
            while values.len() < MAX_LENGTHS {
                match seq.next_element::<f64>()? {
                    Some(value) => values.push(value),
                    None => return Ok(values),
                }
            }
            if seq.next_element::<serde::de::IgnoredAny>()?.is_some() {
                return Err(A::Error::custom("SVG dash length count"));
            }
            Ok(values)
        }
    }
    de.deserialize_seq(Lengths)
}

impl SvgDash {
    pub fn new(values: &[f64], offset: f64) -> Result<Self, SvgError> {
        if values.is_empty()
            || values.len() > MAX_LENGTHS
            || !offset.is_finite()
            || offset.abs() > MAX_VALUE
            || values.iter().any(|v| {
                !v.is_finite() || *v < 0.0 || *v > MAX_VALUE || (*v > 0.0 && (*v as f32) == 0.0)
            })
        {
            return Err(SvgError("dash pattern"));
        }
        let period = values.iter().sum::<f64>()
            * if !values.len().is_multiple_of(2) {
                2.0
            } else {
                1.0
            };
        if !(period > 0.0 && period <= MAX_VALUE) {
            return Err(SvgError("dash period"));
        }
        let mut normalized = offset.rem_euclid(period);
        // rem_euclid may round a tiny negative remainder up to the divisor.
        if normalized == 0.0 || normalized >= period {
            normalized = 0.0;
        }
        let mut lengths = [0.0; MAX_LENGTHS];
        for (target, value) in lengths.iter_mut().zip(values) {
            *target = if *value == 0.0 { 0.0 } else { *value };
        }
        Ok(Self {
            lengths,
            count: values.len() as u8,
            offset: normalized,
        })
    }
    pub fn lengths(&self) -> &[f64] {
        self.lengths.get(..usize::from(self.count)).unwrap_or(&[])
    }
    pub fn offset(&self) -> f64 {
        self.offset
    }
    pub fn normalized_count(&self) -> usize {
        self.lengths().len() * if !self.count.is_multiple_of(2) { 2 } else { 1 }
    }
    pub fn period(&self) -> f64 {
        self.lengths().iter().sum::<f64>()
            * if !self.count.is_multiple_of(2) {
                2.0
            } else {
                1.0
            }
    }
    pub fn has_zero_on_interval(&self) -> bool {
        self.lengths()
            .iter()
            .copied()
            .cycle()
            .take(self.normalized_count())
            .enumerate()
            .any(|(index, value)| index.is_multiple_of(2) && value == 0.0)
    }
    pub(super) fn valid(&self) -> bool {
        Self::new(self.lengths(), self.offset).is_ok_and(|value| value == *self)
    }
}
impl TryFrom<Wire> for SvgDash {
    type Error = SvgError;
    fn try_from(wire: Wire) -> Result<Self, Self::Error> {
        let dash = Self::new(&wire.lengths, wire.offset)?;
        if wire.offset != dash.offset
            || (wire.offset == 0.0 && wire.offset.is_sign_negative())
            || wire
                .lengths
                .iter()
                .any(|value| *value == 0.0 && value.is_sign_negative())
        {
            return Err(SvgError("noncanonical dash state"));
        }
        Ok(dash)
    }
}
impl From<SvgDash> for Wire {
    fn from(dash: SvgDash) -> Self {
        Self {
            lengths: dash.lengths().to_vec(),
            offset: dash.offset,
        }
    }
}

impl SvgShape {
    pub(crate) fn dash_work(&self) -> Result<usize, SvgError> {
        let Some(dash) = self
            .stroke
            .filter(|stroke| stroke.width > 0.0)
            .and_then(|stroke| stroke.dash)
        else {
            return Ok(0);
        };
        if !dash.valid() {
            return Err(SvgError("dash pattern"));
        }
        let mut at = [0.0, 0.0];
        let mut start = at;
        let (mut upper, mut contours) = (0.0, 0usize);
        // Curve length is bounded by its control polygon. L1 distance plus one
        // unit per edge also covers f32 coordinate rounding within the admitted
        // million-unit coordinates. Dashing happens before affine/raster scaling.
        fn edge(at: &mut [f64; 2], upper: &mut f64, point: [f64; 2]) {
            *upper += (point[0] - at[0]).abs() + (point[1] - at[1]).abs() + 1.0;
            *at = point;
        }
        for command in &self.path {
            match *command {
                SvgCommand::Move(point) => {
                    at = point;
                    start = at;
                    contours += 1;
                }
                SvgCommand::Line(point) => edge(&mut at, &mut upper, point),
                SvgCommand::Quad(p, q) => {
                    edge(&mut at, &mut upper, p);
                    edge(&mut at, &mut upper, q);
                }
                SvgCommand::Cubic(p, q, r) => {
                    edge(&mut at, &mut upper, p);
                    edge(&mut at, &mut upper, q);
                    edge(&mut at, &mut upper, r);
                }
                SvgCommand::Close => edge(&mut at, &mut upper, start),
            }
        }
        let work = (upper / dash.period()).ceil() * dash.normalized_count() as f64
            + contours as f64 * dash.normalized_count() as f64;
        if !work.is_finite() || work > MAX_SVG_DASH_WORK as f64 {
            return Err(SvgError("dash work limit"));
        }
        Ok(work as usize)
    }
}
