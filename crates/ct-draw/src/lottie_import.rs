//! A bounded shape-only Lottie subset. Unsupported semantics are errors, never fallbacks.
use std::collections::BTreeMap;

use ct_model::FrameRate;
use ct_model::lottie::{
    LottieArtwork, LottieEase, LottieKey, LottieLayer, LottieOpacityGroup, LottiePaintOpacityTrack,
    LottiePaintTrack, LottieTrack, LottieTransform, LottieTransformGroup, MAX_LOTTIE_KEYS,
};
use ct_model::svg::{SvgCap, SvgCommand, SvgFill, SvgJoin, SvgPaint, SvgShape, SvgStroke};
use serde_json::{Map, Value, value::RawValue};

type Result<T> = std::result::Result<T, String>;
type Object = Map<String, Value>;
type Matrix = [f64; 6];
type ColorTrack = LottieTrack<[f64; 3]>;
type Painted<T> = (T, Option<ColorTrack>, Option<LottieTrack<f64>>);
const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
const MAX_BYTES: usize = 2 * 1024 * 1024;
const MAX_KEYS: usize = MAX_LOTTIE_KEYS;
const MAX_COMMANDS: usize = 10_000;
const MAX_SHAPES: usize = 256;
// Bodymovin's primitive approximation, also within the Lottie 1.0 approximation convention.
const ELLIPSE_TANGENT: f64 = 0.5519;

mod polystars;
mod stroke_dashes;

#[derive(Default)]
struct Budget {
    keys: usize,
    shapes: usize,
    commands: usize,
}

#[derive(Default)]
struct LayerShapes {
    paints: Vec<LottiePaintTrack>,
    opacity: Vec<LottiePaintOpacityTrack>,
    groups: Vec<LottieOpacityGroup>,
    motions: Vec<LottieTransformGroup>,
}

/// Parses static shape geometry with animated transforms, opacity and solid RGB.
pub fn parse_lottie(name: &str, bytes: &[u8]) -> Result<LottieArtwork> {
    if bytes.len() > MAX_BYTES {
        return Err("Lottie exceeds the 2 MiB input limit".into());
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "Lottie must be UTF-8")?;
    // RawValue retains fr's exact decimal text; Value alone can round unsupported fractions.
    let raw: BTreeMap<String, &RawValue> =
        serde_json::from_str(text).map_err(|e| format!("Invalid Lottie JSON: {e}"))?;
    let frame_rate = frame_rate(raw.get("fr").ok_or("Missing Lottie frame rate")?.get())?;
    let value: Value =
        serde_json::from_str(text).map_err(|e| format!("Invalid Lottie JSON: {e}"))?;
    let root = object(&value)?;
    allowed(
        root,
        &[
            "v", "ver", "nm", "w", "h", "ip", "op", "fr", "layers", "ddd", "assets", "markers",
            "meta",
        ],
    )?;
    if let Some(version) = root.get("ver")
        && version.as_u64() != Some(10000)
    {
        return Err("Only Lottie specification version 1.0 is supported".into());
    }
    if let Some(version) = root.get("v") {
        let version = version.as_str().ok_or("Invalid Bodymovin version")?;
        if !version.starts_with("5.") || !version.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
            return Err("Only Bodymovin 5.x compatibility is supported".into());
        }
    }
    flag_off(root, "ddd")?;
    empty_array(root, "assets")?;
    empty_array(root, "markers")?;
    let viewport = [
        integer(required(root, "w")?, 1, 8192)? as u32,
        integer(required(root, "h")?, 1, 8192)? as u32,
    ];
    let in_frame = integer(required(root, "ip")?, -1_000_000, 1_000_000)? as i32;
    let out_frame = integer(required(root, "op")?, -1_000_000, 1_000_000)? as i32;
    if out_frame <= in_frame
        || i64::from(out_frame - in_frame) * i64::from(frame_rate.den)
            > 120 * i64::from(frame_rate.num)
    {
        return Err("Lottie duration must be positive and at most 120 seconds".into());
    }
    let input_layers = array(required(root, "layers")?)?;
    if input_layers.is_empty() || input_layers.len() > 32 {
        return Err("Lottie needs 1..32 shape layers".into());
    }
    let mut budget = Budget::default();
    let mut layers = Vec::new();
    for value in input_layers.iter().rev() {
        layers.push(layer(value, &mut budget)?);
    }
    let artwork = LottieArtwork {
        name: name.to_owned(),
        viewport,
        frame_rate,
        in_frame,
        out_frame,
        layers,
    };
    artwork.validate().map_err(|e| e.to_string())?;
    Ok(artwork)
}

fn object(v: &Value) -> Result<&Object> {
    v.as_object()
        .ok_or_else(|| "Expected a Lottie object".into())
}
fn array(v: &Value) -> Result<&Vec<Value>> {
    v.as_array().ok_or_else(|| "Expected a Lottie array".into())
}
fn required<'a>(o: &'a Object, k: &str) -> Result<&'a Value> {
    o.get(k).ok_or_else(|| format!("Missing Lottie field: {k}"))
}
fn allowed(o: &Object, keys: &[&str]) -> Result<()> {
    if let Some(key) = o.keys().find(|k| !keys.contains(&k.as_str())) {
        return Err(format!("Unsupported Lottie field: {key}"));
    }
    Ok(())
}
fn number(v: &Value, bound: f64) -> Result<f64> {
    let n = v.as_f64().ok_or("Expected a Lottie number")?;
    if n.is_finite() && n.abs() <= bound {
        Ok(n)
    } else {
        Err("Lottie number exceeds supported bounds".into())
    }
}
fn integer(v: &Value, min: i64, max: i64) -> Result<i64> {
    let n = v.as_i64().ok_or("Expected an integer Lottie field")?;
    if (min..=max).contains(&n) {
        Ok(n)
    } else {
        Err("Lottie integer exceeds supported bounds".into())
    }
}
fn flag_off(o: &Object, key: &str) -> Result<()> {
    if let Some(v) = o.get(key)
        && v != &Value::Bool(false)
        && v.as_u64() != Some(0)
    {
        return Err(format!("Unsupported Lottie option: {key}"));
    }
    Ok(())
}
fn empty_array(o: &Object, key: &str) -> Result<()> {
    if let Some(v) = o.get(key)
        && !array(v)?.is_empty()
    {
        return Err(format!("Lottie {key} are unsupported"));
    }
    Ok(())
}

fn frame_rate(raw: &str) -> Result<FrameRate> {
    let raw = raw.trim();
    let (mantissa, exponent) = match raw.find(['e', 'E']) {
        Some(i) => (
            &raw[..i],
            raw[i + 1..]
                .parse::<i32>()
                .map_err(|_| "Invalid Lottie rate exponent")?,
        ),
        None => (raw, 0),
    };
    if !(-100..=100).contains(&exponent) || mantissa.starts_with('-') {
        return Err("Lottie rate is outside 1..120".into());
    }
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let mut digits = format!("{whole}{fraction}");
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err("Invalid decimal Lottie rate".into());
    }
    let mut scale = i32::try_from(fraction.len()).map_err(|_| "Lottie rate precision")? - exponent;
    while scale > 0 && digits.ends_with('0') {
        digits.pop();
        scale -= 1;
    }
    if scale > 6 {
        return Err("Lottie frame rate needs more than six decimal places".into());
    }
    let mut num = digits
        .parse::<u64>()
        .map_err(|_| "Lottie rate exceeds bounds")?;
    if scale < 0 {
        let factor = 10u64
            .checked_pow((-scale) as u32)
            .ok_or("Lottie rate exceeds bounds")?;
        num = num
            .checked_mul(factor)
            .ok_or("Lottie rate exceeds bounds")?;
    }
    let mut den = 10u64.pow(scale.max(0) as u32);
    if num < den || num > 120 * den {
        return Err("Lottie rate is outside 1..120".into());
    }
    let (mut a, mut b) = (num, den);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    num /= a;
    den /= a;
    Ok(FrameRate::new(num as u32, den as u32))
}

fn layer(v: &Value, budget: &mut Budget) -> Result<LottieLayer> {
    let o = object(v)?;
    allowed(
        o,
        &[
            "ty",
            "nm",
            "ind",
            "ip",
            "op",
            "ks",
            "shapes",
            "ddd",
            "hd",
            "ao",
            "bm",
            "st",
            "sr",
            "tt",
            "td",
            "hasMask",
            "masksProperties",
            "ef",
        ],
    )?;
    if integer(required(o, "ty")?, 0, 100)? != 4 {
        return Err("Only Lottie shape layers are supported".into());
    }
    for k in ["ddd", "hd", "ao", "bm", "tt", "td", "hasMask"] {
        flag_off(o, k)?;
    }
    for k in ["masksProperties", "ef"] {
        empty_array(o, k)?;
    }
    if let Some(v) = o.get("st")
        && number(v, 1e6)? != 0.0
    {
        return Err("Lottie layer time offsets are unsupported".into());
    }
    if let Some(v) = o.get("sr")
        && number(v, 1e6)? != 1.0
    {
        return Err("Lottie layer time stretch is unsupported".into());
    }
    let in_frame = number(required(o, "ip")?, 1e6)?;
    let out_frame = number(required(o, "op")?, 1e6)?;
    if out_frame <= in_frame {
        return Err("Lottie layer interval must be positive".into());
    }
    let ks = object(required(o, "ks")?)?;
    let transform = layer_transform(ks, budget)?;
    let opacity = ks.get("o").map_or(Ok(LottieTrack::Static(100.0)), |v| {
        track(v, budget, |value| {
            let value = scalar(value, 100.0)?;
            if value < 0.0 {
                return Err("Lottie layer opacity must be in 0..100".into());
            }
            Ok(value)
        })
    })?;
    let mut data = LayerShapes::default();
    let shapes = scope(
        array(required(o, "shapes")?)?,
        IDENTITY,
        0,
        budget,
        &mut data,
        0,
        false,
    )?;
    if shapes.is_empty() {
        return Err("Lottie layer contains no supported painted shape".into());
    }
    let layer = LottieLayer {
        in_frame,
        out_frame,
        transform,
        opacity,
        shapes,
        paint_tracks: data.paints,
        paint_opacity_tracks: data.opacity,
        opacity_groups: data.groups,
        transform_groups: data.motions,
    };
    if (!layer.transform_groups.is_empty() || layer.uses_sibling_group_animation())
        && array(required(o, "shapes")?)?
            .last()
            .is_some_and(|value| value.get("ty").and_then(Value::as_str) == Some("tr"))
    {
        return Err("Animated direct Lottie groups cannot have a root shape transform".into());
    }
    Ok(layer)
}

fn property(v: &Value) -> Result<(&Value, bool)> {
    let o = object(v)?;
    allowed(o, &["a", "k", "ix", "s"])?;
    flag_off(o, "s")?;
    let animated = o.get("a").map_or(Ok(0), |v| integer(v, 0, 1))? == 1;
    Ok((required(o, "k")?, animated))
}
fn static_value(v: &Value) -> Result<&Value> {
    let (v, animated) = property(v)?;
    if animated {
        return Err(
            "Animated Lottie geometry, anchors and group transforms are unsupported".into(),
        );
    }
    Ok(v)
}
fn scalar(v: &Value, bound: f64) -> Result<f64> {
    if let Some(a) = v.as_array() {
        if a.len() != 1 {
            return Err("Expected a scalar Lottie value".into());
        }
        number(&a[0], bound)
    } else {
        number(v, bound)
    }
}
fn vector(v: &Value, bound: f64, z: f64) -> Result<[f64; 2]> {
    let a = array(v)?;
    if a.len() != 2 && a.len() != 3 {
        return Err("Expected a 2D Lottie vector".into());
    }
    if a.len() == 3 && number(&a[2], bound.max(100.0))? != z {
        return Err("3D Lottie vectors are unsupported".into());
    }
    Ok([number(&a[0], bound)?, number(&a[1], bound)?])
}
fn static_scalar(o: &Object, k: &str, default: f64, bound: f64) -> Result<f64> {
    o.get(k)
        .map_or(Ok(default), |v| scalar(static_value(v)?, bound))
}
fn static_vector(o: &Object, k: &str, default: [f64; 2], bound: f64, z: f64) -> Result<[f64; 2]> {
    o.get(k)
        .map_or(Ok(default), |v| vector(static_value(v)?, bound, z))
}
fn transform_fields(o: &Object, shape: bool, animated_opacity: bool) -> Result<()> {
    if shape {
        allowed(
            o,
            &[
                "ty", "nm", "mn", "ix", "hd", "a", "p", "s", "r", "o", "sk", "sa",
            ],
        )?;
        flag_off(o, "hd")?;
    } else {
        allowed(o, &["a", "p", "s", "r", "o", "sk", "sa"])?;
    }
    if shape && !animated_opacity && static_scalar(o, "o", 100.0, 100.0)? < 0.0 {
        return Err("Lottie group opacity must be in 0..100".into());
    }
    if static_scalar(o, "sk", 0.0, 1e6)? != 0.0 || static_scalar(o, "sa", 0.0, 1e6)? != 0.0 {
        return Err("Lottie skew transforms are unsupported".into());
    }
    Ok(())
}
fn layer_transform(o: &Object, budget: &mut Budget) -> Result<LottieTransform> {
    transform_fields(o, false, false)?;
    transform_tracks(o, budget)
}

fn transform_tracks(o: &Object, budget: &mut Budget) -> Result<LottieTransform> {
    let anchor = static_vector(o, "a", [0.0, 0.0], 100_000.0, 0.0)?;
    let position = o
        .get("p")
        .map_or(Ok(LottieTrack::Static([0.0, 0.0])), |v| {
            track(v, budget, |v| vector(v, 100_000.0, 0.0))
        })?;
    let scale = o
        .get("s")
        .map_or(Ok(LottieTrack::Static([100.0, 100.0])), |v| {
            track(v, budget, |v| vector(v, 1600.0, 100.0))
        })?;
    let rotation = o.get("r").map_or(Ok(LottieTrack::Static(0.0)), |v| {
        track(v, budget, |v| scalar(v, 10_000.0))
    })?;
    Ok(LottieTransform {
        anchor,
        position,
        scale,
        rotation,
    })
}

fn track<T: Clone + PartialEq>(
    v: &Value,
    budget: &mut Budget,
    read: impl Fn(&Value) -> Result<T>,
) -> Result<LottieTrack<T>> {
    let (v, animated) = property(v)?;
    if !animated {
        return read(v).map(LottieTrack::Static);
    }
    let input = array(v)?;
    if input.len() < 2 || input.len() > MAX_KEYS.saturating_sub(budget.keys) {
        return Err("Lottie keyframe count is outside 2..4096".into());
    }
    budget.keys += input.len();
    let mut keys: Vec<LottieKey<T>> = Vec::new();
    for (i, v) in input.iter().enumerate() {
        let o = object(v)?;
        allowed(o, &["t", "s", "e", "h", "i", "o", "to", "ti", "n"])?;
        spatial_tangents(o)?;
        let frame = number(required(o, "t")?, 1e6)?;
        if keys.last().is_some_and(|k| k.frame >= frame) {
            return Err("Lottie keyframe times must strictly increase".into());
        }
        let value = if let Some(v) = o.get("s") {
            read(v)?
        } else if i == input.len() - 1 && i > 0 {
            let previous = object(&input[i - 1])?;
            if previous.get("h").and_then(Value::as_i64) == Some(1) {
                return Err("A terminal hold keyframe needs its own value".into());
            }
            read(required(previous, "e")?)?
        } else {
            return Err("A nonterminal Lottie keyframe needs a start value".into());
        };
        if i > 0 {
            let previous = object(&input[i - 1])?;
            if let Some(end) = previous.get("e")
                && read(end)? != value
            {
                return Err("Conflicting Lottie end and next start values are unsupported".into());
            }
        }
        let easing = easing(o, i + 1 == input.len())?;
        keys.push(LottieKey {
            frame,
            value,
            easing,
        });
    }
    Ok(LottieTrack::Keyframes(keys))
}
fn spatial_tangents(o: &Object) -> Result<()> {
    match (o.get("to"), o.get("ti")) {
        (None, None) => Ok(()),
        (Some(a), Some(b)) => {
            for v in [a, b] {
                let a = array(v)?;
                if !(2..=3).contains(&a.len()) || a.iter().any(|v| v.as_f64() != Some(0.0)) {
                    return Err("Nonzero Lottie spatial tangents are unsupported".into());
                }
            }
            Ok(())
        }
        _ => Err("Lottie spatial tangent pairs must be complete".into()),
    }
}
fn easing(o: &Object, last: bool) -> Result<LottieEase> {
    let hold = o.get("h").map_or(Ok(0), |v| integer(v, 0, 1))? == 1;
    let read_handle = |v: &Value| -> Result<[f64; 2]> {
        let o = object(v)?;
        allowed(o, &["x", "y"])?;
        let component = |v: &Value| -> Result<f64> {
            let n = if let Some(a) = v.as_array() {
                if a.is_empty() || a.len() > 3 {
                    return Err("Unsupported Lottie easing axes".into());
                }
                let first = number(&a[0], 1.0)?;
                if a.iter().any(|v| v.as_f64() != Some(first)) {
                    return Err("Independent axis easing is unsupported".into());
                }
                first
            } else {
                number(v, 1.0)?
            };
            if n < 0.0 {
                return Err("Lottie easing overshoot is unsupported".into());
            }
            Ok(n)
        };
        Ok([component(required(o, "x")?)?, component(required(o, "y")?)?])
    };
    let out = o.get("o").map(read_handle).transpose()?;
    let input = o.get("i").map(read_handle).transpose()?;
    if hold {
        return Ok(LottieEase::Hold);
    }
    match (out, input) {
        (None, None) if last => Ok(LottieEase::Linear),
        (Some(out), Some(input)) if out[0] == out[1] && input[0] == input[1] => {
            Ok(LottieEase::Linear)
        }
        (Some(out), Some(input)) => Ok(LottieEase::Cubic { out, input }),
        _ => Err("Moving Lottie keys require both temporal easing handles".into()),
    }
}

fn mul(l: Matrix, r: Matrix) -> Result<Matrix> {
    let m = [
        l[0] * r[0] + l[2] * r[1],
        l[1] * r[0] + l[3] * r[1],
        l[0] * r[2] + l[2] * r[3],
        l[1] * r[2] + l[3] * r[3],
        l[0] * r[4] + l[2] * r[5] + l[4],
        l[1] * r[4] + l[3] * r[5] + l[5],
    ];
    if m.iter().any(|v| !v.is_finite() || v.abs() > 1e6) {
        return Err("Lottie group transform exceeds bounds".into());
    }
    Ok(m)
}
fn group_transform(o: &Object, animated_opacity: bool) -> Result<Matrix> {
    transform_fields(o, true, animated_opacity)?;
    let a = static_vector(o, "a", [0.0, 0.0], 100_000.0, 0.0)?;
    let p = static_vector(o, "p", [0.0, 0.0], 100_000.0, 0.0)?;
    let s = static_vector(o, "s", [100.0, 100.0], 1600.0, 100.0)?;
    let r = static_scalar(o, "r", 0.0, 10_000.0)?.to_radians();
    let (sin, cos) = r.sin_cos();
    let m = [
        cos * s[0] / 100.0,
        sin * s[0] / 100.0,
        -sin * s[1] / 100.0,
        cos * s[1] / 100.0,
        p[0],
        p[1],
    ];
    mul(m, [1.0, 0.0, 0.0, 1.0, -a[0], -a[1]])
}
fn kind(o: &Object) -> Result<&str> {
    required(o, "ty")?
        .as_str()
        .ok_or_else(|| "Invalid Lottie shape type".into())
}

fn scope(
    items: &[Value],
    parent: Matrix,
    depth: usize,
    budget: &mut Budget,
    data: &mut LayerShapes,
    shape_offset: usize,
    inside_nonopaque: bool,
) -> Result<Vec<SvgShape>> {
    if depth > 16 || items.len() > 1024 {
        return Err("Lottie shape scope exceeds limits".into());
    }
    let mut matrix = parent;
    let mut opacity = 100.0;
    let mut opacity_track = None;
    let mut motion = None;
    let mut end = items.len();
    if let Some(v) = items.last()
        && kind(object(v)?)? == "tr"
    {
        let transform = object(v)?;
        let opacity_animated = transform.get("o").map_or(Ok(false), |value| {
            property(value).map(|(_, animated)| animated)
        })?;
        if opacity_animated {
            if depth != 1 {
                return Err("Only direct Lottie groups can animate group opacity".into());
            }
            opacity_track = Some(paint_opacity(transform, budget)?);
        } else {
            opacity = static_scalar(transform, "o", 100.0, 100.0)?;
        }
        let animated = ["p", "s", "r"].into_iter().try_fold(false, |found, name| {
            transform.get(name).map_or(Ok(found), |value| {
                property(value).map(|(_, animated)| found || animated)
            })
        })?;
        if animated {
            if depth != 1 || parent != IDENTITY {
                return Err(
                    "Only direct Lottie groups without a root transform can animate group motion"
                        .into(),
                );
            }
            transform_fields(transform, true, opacity_animated)?;
            motion = Some(transform_tracks(transform, budget)?);
            // This group's transform is sampled later, outside the static
            // descendant matrices. No ancestor matrix is commuted through it.
        } else {
            matrix = mul(parent, group_transform(transform, opacity_animated)?)?;
        }
        end -= 1;
    }
    let nonopaque = opacity < 100.0 || opacity_track.is_some();
    if nonopaque && (depth == 0 || inside_nonopaque) {
        return Err("Only explicit disjoint nonopaque Lottie shape groups are supported; nested nonopaque groups refuse".into());
    }
    let items = &items[..end];
    if items.is_empty() {
        return Err("Lottie shape scope is empty".into());
    }
    if items
        .iter()
        .all(|v| v.get("ty").and_then(Value::as_str) == Some("gr"))
    {
        let mut result = Vec::new();
        for v in items.iter().rev() {
            let o = object(v)?;
            allowed(o, &["ty", "nm", "mn", "ix", "cix", "hd", "np", "it"])?;
            flag_off(o, "hd")?;
            result.extend(scope(
                array(required(o, "it")?)?,
                matrix,
                depth + 1,
                budget,
                data,
                shape_offset + result.len(),
                inside_nonopaque || nonopaque,
            )?);
        }
        if nonopaque {
            data.groups.push(LottieOpacityGroup {
                first_shape: shape_offset,
                end_shape: shape_offset + result.len(),
                opacity,
                opacity_track,
            });
        }
        if let Some(transform) = motion {
            data.motions.push(LottieTransformGroup {
                first_shape: shape_offset,
                end_shape: shape_offset + result.len(),
                transform,
            });
        }
        return Ok(result);
    }
    // One geometry per styled scope avoids approximating compound fill/stroke compositing.
    if items.len() < 2 || items.len() > 3 {
        return Err("Each Lottie scope needs one geometry and a fill and/or stroke".into());
    }
    let path = geometry(object(&items[0])?)?;
    let mut fill = None;
    let mut stroke = None;
    for (i, v) in items[1..].iter().enumerate() {
        let o = object(v)?;
        match kind(o)? {
            "st" if i == 0 && stroke.is_none() => {
                let (value, color, opacity) = stroke_style(o, budget)?;
                stroke = Some(value);
                if let Some(color) = color {
                    data.paints.push(LottiePaintTrack {
                        shape: shape_offset,
                        stroke: true,
                        color,
                    });
                }
                if let Some(opacity) = opacity {
                    data.opacity.push(LottiePaintOpacityTrack {
                        shape: shape_offset,
                        stroke: true,
                        opacity,
                    });
                }
            }
            "fl" if fill.is_none() => {
                let (value, color, opacity) = fill_style(o, budget)?;
                fill = Some(value);
                if let Some(color) = color {
                    data.paints.push(LottiePaintTrack {
                        shape: shape_offset,
                        stroke: false,
                        color,
                    });
                }
                if let Some(opacity) = opacity {
                    data.opacity.push(LottiePaintOpacityTrack {
                        shape: shape_offset,
                        stroke: false,
                        opacity,
                    });
                }
            }
            _ => {
                return Err(
                    "Unsupported Lottie paint order; use geometry, optional stroke, then fill"
                        .into(),
                );
            }
        }
    }
    budget.shapes += 1;
    budget.commands = budget
        .commands
        .checked_add(path.len())
        .ok_or("Lottie command budget")?;
    if budget.shapes > MAX_SHAPES || budget.commands > MAX_COMMANDS {
        return Err("Lottie exceeds its shape/path limits".into());
    }
    if nonopaque {
        data.groups.push(LottieOpacityGroup {
            first_shape: shape_offset,
            end_shape: shape_offset + 1,
            opacity,
            opacity_track,
        });
    }
    if let Some(transform) = motion {
        data.motions.push(LottieTransformGroup {
            first_shape: shape_offset,
            end_shape: shape_offset + 1,
            transform,
        });
    }
    Ok(vec![SvgShape {
        path,
        transform: matrix,
        fill,
        stroke,
    }])
}

fn color_value(value: &Value) -> Result<[f64; 3]> {
    let c = array(value)?;
    if c.len() != 3 && c.len() != 4 {
        return Err("Lottie paint needs RGB or RGBA".into());
    }
    // The specification notes commonly ignored fourth components. Preserve the
    // existing narrow policy: only alpha1 is unambiguous; use paint o.
    if c.len() == 4 && number(&c[3], 1.0)? != 1.0 {
        return Err(
            "Nonopaque fourth Lottie color components are unsupported; use paint opacity".into(),
        );
    }
    let mut color = [0.0; 3];
    for (channel, value) in color.iter_mut().zip(c) {
        *channel = number(value, 1.0)?;
        if *channel < 0.0 {
            return Err("Lottie paint channels must be in 0..1".into());
        }
    }
    Ok(color)
}

fn paint_style(o: &Object, budget: &mut Budget) -> Result<Painted<SvgPaint>> {
    flag_off(o, "hd")?;
    flag_off(o, "bm")?;
    let source = required(o, "c")?;
    let (values, animated) = property(source)?;
    if animated {
        let keys = array(values)?;
        if keys.len() < 2 || keys.len() > MAX_KEYS.saturating_sub(budget.keys) {
            return Err("Lottie keyframe count is outside 2..4096".into());
        }
        for key in keys {
            let key = object(key)?;
            if key.contains_key("to") || key.contains_key("ti") {
                return Err("Lottie color spatial tangents are unsupported".into());
            }
            // Validate unused terminal e values too, not merely the values the
            // normalized track will need during interpolation.
            for name in ["s", "e"] {
                if let Some(value) = key.get(name) {
                    color_value(value)?;
                }
            }
        }
    }
    let track = track(source, budget, color_value)?;
    let (original, animated) = match track {
        LottieTrack::Static(color) => (color, None),
        LottieTrack::Keyframes(ref keys) => (keys[0].value, Some(track)),
    };
    let [r, g, b] = original.map(|value| (value * 255.0).round() as u8);
    let opacity = paint_opacity(o, budget)?;
    let (static_opacity, animated_opacity) = match opacity {
        LottieTrack::Static(value) => ((value / 100.0) as f32, None),
        LottieTrack::Keyframes(_) => (1.0, Some(opacity)),
    };
    Ok((
        SvgPaint {
            original: [r, g, b, 255],
            override_color: None,
            opacity: static_opacity,
            gradient: None,
        },
        animated,
        animated_opacity,
    ))
}

fn paint_opacity(o: &Object, budget: &mut Budget) -> Result<LottieTrack<f64>> {
    let Some(source) = o.get("o") else {
        return Ok(LottieTrack::Static(100.0));
    };
    let read = |value: &Value| {
        let value = scalar(value, 100.0)?;
        if value < 0.0 {
            return Err("Lottie paint opacity must be in 0..100".into());
        }
        Ok(value)
    };
    let (values, animated) = property(source)?;
    if animated {
        let keys = array(values)?;
        if keys.len() < 2 || keys.len() > MAX_KEYS.saturating_sub(budget.keys) {
            return Err("Lottie keyframe count is outside 2..4096".into());
        }
        for key in keys {
            let key = object(key)?;
            if key.contains_key("to") || key.contains_key("ti") {
                return Err("Lottie paint opacity spatial tangents are unsupported".into());
            }
            // Terminal e values are unused for sampling, but remain validated.
            for name in ["s", "e"] {
                if let Some(value) = key.get(name) {
                    read(value)?;
                }
            }
        }
    }
    track(source, budget, read)
}

fn fill_style(o: &Object, budget: &mut Budget) -> Result<Painted<SvgFill>> {
    allowed(o, &["ty", "nm", "mn", "ix", "hd", "bm", "c", "o", "r"])?;
    let rule = o.get("r").map_or(Ok(1), |v| integer(v, 1, 2))?;
    let (paint, color, opacity) = paint_style(o, budget)?;
    Ok((
        SvgFill {
            paint,
            even_odd: rule == 2,
        },
        color,
        opacity,
    ))
}
fn stroke_style(o: &Object, budget: &mut Budget) -> Result<Painted<SvgStroke>> {
    allowed(
        o,
        &[
            "ty", "nm", "mn", "ix", "hd", "bm", "c", "o", "w", "lc", "lj", "ml", "d",
        ],
    )?;
    let width = static_scalar(o, "w", 1.0, 1e6)?;
    if width < 0.0 {
        return Err("Lottie stroke width must be nonnegative".into());
    }
    let cap = match o.get("lc").map_or(Ok(2), |v| integer(v, 1, 3))? {
        1 => SvgCap::Butt,
        2 => SvgCap::Round,
        _ => SvgCap::Square,
    };
    let join = match o.get("lj").map_or(Ok(2), |v| integer(v, 1, 3))? {
        1 => SvgJoin::Miter,
        2 => SvgJoin::Round,
        _ => SvgJoin::Bevel,
    };
    let miter_limit = o.get("ml").map_or(Ok(4.0), |v| number(v, 1000.0))?;
    if miter_limit < 1.0 {
        return Err("Lottie miter limit must be at least 1".into());
    }
    let (paint, color, opacity) = paint_style(o, budget)?;
    Ok((
        SvgStroke {
            paint,
            width,
            cap,
            join,
            miter_limit,
            dash: stroke_dashes::parse(o.get("d"))?,
        },
        color,
        opacity,
    ))
}

fn geometry(o: &Object) -> Result<Vec<SvgCommand>> {
    flag_off(o, "hd")?;
    let direction = o.get("d").map_or(Ok(1), |v| integer(v, 1, 3))?;
    match kind(o)? {
        "sr" => polystars::parse(o),
        "sh" => {
            allowed(o, &["ty", "nm", "mn", "ix", "ind", "hd", "d", "ks"])?;
            if direction != 1 {
                return Err("Explicit direction on a custom Lottie path is unsupported".into());
            }
            let p = object(static_value(required(o, "ks")?)?)?;
            allowed(p, &["v", "i", "o", "c"])?;
            let vertices = array(required(p, "v")?)?;
            let incoming = array(required(p, "i")?)?;
            let outgoing = array(required(p, "o")?)?;
            if vertices.is_empty()
                || vertices.len() > MAX_COMMANDS - 2
                || vertices.len() != incoming.len()
                || vertices.len() != outgoing.len()
            {
                return Err("Lottie path vertex/tangent counts are invalid".into());
            }
            let points = vertices.iter().map(point).collect::<Result<Vec<_>>>()?;
            let ins = incoming.iter().map(point).collect::<Result<Vec<_>>>()?;
            let outs = outgoing.iter().map(point).collect::<Result<Vec<_>>>()?;
            let closed = required(p, "c")?
                .as_bool()
                .ok_or("Invalid Lottie closed-path flag")?;
            bezier(&points, &ins, &outs, closed, false)
        }
        "rc" | "el" => {
            let ellipse = kind(o)? == "el";
            if ellipse {
                allowed(o, &["ty", "nm", "mn", "ix", "hd", "d", "p", "s"])?;
            } else {
                allowed(o, &["ty", "nm", "mn", "ix", "hd", "d", "p", "s", "r"])?;
            }
            let [x, y] = static_vector(o, "p", [0.0, 0.0], 1e6, 0.0)?;
            let [w, h] = static_vector(o, "s", [0.0, 0.0], 1e6, 0.0)?;
            if w <= 0.0 || h <= 0.0 {
                return Err("Lottie primitive size must be positive".into());
            }
            let (rx, ry) = (w / 2.0, h / 2.0);
            if ellipse {
                let (tx, ty) = (rx * ELLIPSE_TANGENT, ry * ELLIPSE_TANGENT);
                bezier(
                    &[[x, y - ry], [x + rx, y], [x, y + ry], [x - rx, y]],
                    &[[-tx, 0.0], [0.0, -ty], [tx, 0.0], [0.0, ty]],
                    &[[tx, 0.0], [0.0, ty], [-tx, 0.0], [0.0, -ty]],
                    true,
                    direction == 3,
                )
            } else {
                let radius = static_scalar(o, "r", 0.0, 1e6)?;
                if radius < 0.0 {
                    return Err("Lottie rectangle roundness must be nonnegative".into());
                }
                let r = radius.min(rx).min(ry);
                if r == 0.0 {
                    return bezier(
                        &[
                            [x + rx, y - ry],
                            [x + rx, y + ry],
                            [x - rx, y + ry],
                            [x - rx, y - ry],
                        ],
                        &[[0.0; 2]; 4],
                        &[[0.0; 2]; 4],
                        true,
                        direction == 3,
                    );
                }
                let t = r * ELLIPSE_TANGENT;
                bezier(
                    &[
                        [x + rx, y - ry + r],
                        [x + rx, y + ry - r],
                        [x + rx - r, y + ry],
                        [x - rx + r, y + ry],
                        [x - rx, y + ry - r],
                        [x - rx, y - ry + r],
                        [x - rx + r, y - ry],
                        [x + rx - r, y - ry],
                    ],
                    &[
                        [0.0, -t],
                        [0.0, 0.0],
                        [t, 0.0],
                        [0.0, 0.0],
                        [0.0, t],
                        [0.0, 0.0],
                        [-t, 0.0],
                        [0.0, 0.0],
                    ],
                    &[
                        [0.0, 0.0],
                        [0.0, t],
                        [0.0, 0.0],
                        [-t, 0.0],
                        [0.0, 0.0],
                        [0.0, -t],
                        [0.0, 0.0],
                        [t, 0.0],
                    ],
                    true,
                    direction == 3,
                )
            }
        }
        _ => Err("Unsupported static Lottie shape geometry".into()),
    }
}
fn point(v: &Value) -> Result<[f64; 2]> {
    let a = array(v)?;
    if a.len() != 2 {
        return Err("Lottie path vertices and tangents must be 2D".into());
    }
    Ok([number(&a[0], 1e6)?, number(&a[1], 1e6)?])
}
fn bezier(
    v: &[[f64; 2]],
    incoming: &[[f64; 2]],
    outgoing: &[[f64; 2]],
    closed: bool,
    reverse: bool,
) -> Result<Vec<SvgCommand>> {
    let mut result = vec![SvgCommand::Move(v[0])];
    let index = |i: usize| {
        if reverse {
            (v.len() - i) % v.len()
        } else {
            i % v.len()
        }
    };
    for i in 1..(v.len() + usize::from(closed)) {
        let (a, b) = (index(i - 1), index(i));
        let out = if reverse { incoming[a] } else { outgoing[a] };
        let input = if reverse { outgoing[b] } else { incoming[b] };
        if out == [0.0, 0.0] && input == [0.0, 0.0] {
            result.push(SvgCommand::Line(v[b]));
        } else {
            let p = [v[a][0] + out[0], v[a][1] + out[1]];
            let q = [v[b][0] + input[0], v[b][1] + input[1]];
            if p.into_iter()
                .chain(q)
                .any(|n| !n.is_finite() || n.abs() > 1e6)
            {
                return Err("Lottie path controls exceed bounds".into());
            }
            result.push(SvgCommand::Cubic(p, q, v[b]));
        }
    }
    if closed {
        result.push(SvgCommand::Close);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    mod animated_group_opacity;
    mod combined_group;
    mod dashes;
    mod group_motion;
    mod group_opacity;
    mod opacity;
    mod paint_opacity;
    mod paints;
    mod polystars;
    mod sibling_groups;
    fn fixture() -> Value {
        json!({"v":"5.12.2","w":64,"h":48,"ip":0,"op":60,"fr":30,"assets":[],"layers":[{
            "ty":4,"ip":0,"op":60,"st":0,"sr":1,"ks":{"p":{"a":0,"k":[0,0,0]},"s":{"a":0,"k":[100,100,100]},"a":{"a":0,"k":[0,0,0]},"r":{"a":0,"k":0},"o":{"a":0,"k":100}},
            "shapes":[{"ty":"rc","d":1,"p":{"a":0,"k":[16,12]},"s":{"a":0,"k":[16,12]},"r":{"a":0,"k":0}},
                {"ty":"fl","c":{"a":0,"k":[1,0,0,1]},"o":{"a":0,"k":100},"r":1}]}]})
    }
    fn parse(v: &Value) -> Result<LottieArtwork> {
        parse_lottie("fixture", &serde_json::to_vec(v).unwrap())
    }

    #[test]
    fn exact_decimal_rates_and_static_reverse_layer_order() {
        assert_eq!(frame_rate("29.97").unwrap(), FrameRate::new(2997, 100));
        assert_eq!(frame_rate("2.997e1").unwrap(), FrameRate::new(2997, 100));
        assert!(frame_rate("30.00000000000000001").is_err());
        assert!(frame_rate("29.9700001").is_err());
        assert!(frame_rate("1e-2147483648").is_err());
        let mut v = fixture();
        let mut back = v["layers"][0].clone();
        back["shapes"][1]["c"]["k"] = json!([0, 0, 1, 1]);
        v["layers"].as_array_mut().unwrap().push(back);
        let a = parse(&v).unwrap();
        assert_eq!(
            a.layers[0].shapes[0].fill.unwrap().paint.original,
            [0, 0, 255, 255]
        );
        assert_eq!(
            a.layers[1].shapes[0].fill.unwrap().paint.original,
            [255, 0, 0, 255]
        );
    }

    #[test]
    fn current_key_handles_terminal_end_value_and_hold_are_preserved() {
        let mut v = fixture();
        v["layers"][0]["ks"]["p"] = json!({"a":1,"k":[
            {"t":0,"s":[0,0,0],"e":[20,10,0],"o":{"x":[0.2,0.2],"y":[0,0]},"i":{"x":[0.8,0.8],"y":[1,1]},"to":[0,0,0],"ti":[0,0,0]},
            {"t":30}]});
        v["layers"][0]["ks"]["r"] = json!({"a":1,"k":[{"t":0,"s":[0],"h":1},{"t":30,"s":[90]}]});
        let a = parse(&v).unwrap();
        let LottieTrack::Keyframes(keys) = &a.layers[0].transform.position else {
            panic!()
        };
        assert_eq!(keys[1].value, [20.0, 10.0]);
        assert_eq!(
            keys[0].easing,
            LottieEase::Cubic {
                out: [0.2, 0.0],
                input: [0.8, 1.0]
            }
        );
        let LottieTrack::Keyframes(keys) = &a.layers[0].transform.rotation else {
            panic!()
        };
        assert_eq!(keys[0].easing, LottieEase::Hold);
        v["layers"][0]["ks"]["p"]["k"][0]["o"]["x"] = json!([0.2, 0.3]);
        assert!(parse(&v).is_err());
    }

    #[test]
    fn unsupported_resources_style_order_and_spatial_motion_refuse() {
        let base = fixture();
        let mut v = base.clone();
        v["assets"] = json!([{"id":"image","p":"secret.png"}]);
        assert!(parse(&v).is_err());
        let mut v = base.clone();
        v["layers"][0]["parent"] = json!(2);
        assert!(parse(&v).is_err());
        let mut v = base.clone();
        v["layers"][0]["shapes"]
            .as_array_mut()
            .unwrap()
            .push(json!({"ty":"st","c":{"a":0,"k":[0,0,0,1]},"w":{"a":0,"k":2}}));
        assert!(parse(&v).is_err());
        let mut v = base;
        v["layers"][0]["ks"]["p"] = json!({"a":1,"k":[{"t":0,"s":[0,0],"e":[10,0],"to":[1,0],"ti":[0,0],"h":1},{"t":30,"s":[10,0]}]});
        assert!(parse(&v).is_err());
    }
}
