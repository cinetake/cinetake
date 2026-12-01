//! Admission of bounded clip-color expressions, without creating a GPU object.
//!
//! The caller supplies finite RGB, visible-quad UV and progress in 0..=1, and
//! finite parameters in -2..=2. Alpha, textures and all resources remain host-owned.

use wgpu::naga::{self, BinaryOperator, Expression, Handle, Literal, MathFunction, Statement};

const MAX_BYTES: usize = 2048;
const MAX_TOKENS: usize = 256;
const MAX_NESTING: usize = 16;
const MAX_NODES: usize = 64;
const MAX_DEPTH: u8 = 5;

/// One frame's edited recorded position, normalized to the sidecar's original
/// recording dimensions. Unavailable data is distinct from the valid origin.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RecordedCursor {
    pub position: [f32; 2],
    pub available: bool,
}

impl RecordedCursor {
    pub fn sample(position: [f32; 2], available: bool) -> Self {
        if available
            && position
                .iter()
                .all(|v| v.is_finite() && (0.0..=1.0).contains(v))
        {
            Self {
                position,
                available,
            }
        } else {
            Self::default()
        }
    }
}

/// Returns the fixed ABI function only after source, type, IR and arithmetic checks.
/// This is not a GPU compilation, pipeline validation or a driver-work timeout.
pub fn color_function(expression: &str) -> Result<String, String> {
    function(expression, false)
}

/// Distinct opt-in ABI; the original entrypoint continues to reject cursor names.
pub fn cursor_color_function(expression: &str) -> Result<String, String> {
    function(expression, true)
}

fn function(expression: &str, cursor: bool) -> Result<String, String> {
    check_tokens(expression, cursor)?;
    let extra = if cursor {
        ", cursor: vec2f, cursor_available: f32"
    } else {
        ""
    };
    let source = format!(
        "fn ct_custom_color(rgb: vec3f, uv: vec2f, progress: f32, p: vec4f{extra}) -> vec3f {{ return {expression}; }}\n"
    );
    let module = naga::front::wgsl::parse_str(&source)
        .map_err(|error| detail("Invalid color expression", error))?;
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .map_err(|error| detail("Invalid color expression types", error))?;
    check_module(&module, cursor)?;
    Ok(source)
}

fn detail(context: &str, error: impl std::fmt::Display) -> String {
    format!("{context}: {error}").chars().take(512).collect()
}

fn refusal(message: &str) -> String {
    format!("Unsupported color expression: {message}")
}

// This whitelist also covers source which Naga would constant-fold away. In
// particular, checking the final IR alone would not reject every forbidden call.
fn check_tokens(source: &str, cursor: bool) -> Result<(), String> {
    if source.is_empty() || source.len() > MAX_BYTES || !source.is_ascii() {
        return Err(refusal("expected 1..2048 ASCII bytes"));
    }
    let bytes = source.as_bytes();
    let mut at = 0;
    let mut tokens = 0;
    let mut nesting = 0;
    let mut member = false;
    while at < bytes.len() {
        let byte = bytes[at];
        if matches!(byte, b' ' | b'\t' | b'\r' | b'\n') {
            at += 1;
            continue;
        }
        tokens += 1;
        if tokens > MAX_TOKENS {
            return Err(refusal("too many source tokens"));
        }
        if byte.is_ascii_alphabetic() || byte == b'_' {
            let begin = at;
            at += 1;
            while at < bytes.len() && (bytes[at].is_ascii_alphanumeric() || bytes[at] == b'_') {
                at += 1;
            }
            let name = &source[begin..at];
            let allowed = if member {
                (1..=4).contains(&name.len())
                    && (name.bytes().all(|b| b"xyzw".contains(&b))
                        || name.bytes().all(|b| b"rgba".contains(&b)))
            } else {
                matches!(
                    name,
                    "rgb"
                        | "uv"
                        | "progress"
                        | "p"
                        | "vec2f"
                        | "vec3f"
                        | "vec4f"
                        | "abs"
                        | "min"
                        | "max"
                        | "mix"
                        | "dot"
                        | "sin"
                        | "cos"
                ) || (cursor && matches!(name, "cursor" | "cursor_available"))
            };
            if !allowed {
                return Err(refusal("unknown name, constructor or operation"));
            }
            member = false;
            continue;
        }
        if member {
            return Err(refusal("expected a vector component after dot"));
        }
        if byte.is_ascii_digit()
            || (byte == b'.' && bytes.get(at + 1).is_some_and(u8::is_ascii_digit))
        {
            let begin = at;
            while bytes.get(at).is_some_and(u8::is_ascii_digit) {
                at += 1;
            }
            if bytes.get(at) == Some(&b'.') {
                at += 1;
                while bytes.get(at).is_some_and(u8::is_ascii_digit) {
                    at += 1;
                }
            }
            if matches!(bytes.get(at), Some(b'e' | b'E')) {
                at += 1;
                if matches!(bytes.get(at), Some(b'+' | b'-')) {
                    at += 1;
                }
                let exponent = at;
                while bytes.get(at).is_some_and(u8::is_ascii_digit) {
                    at += 1;
                }
                if exponent == at {
                    return Err(refusal("incomplete decimal exponent"));
                }
            }
            let value = source[begin..at]
                .parse::<f64>()
                .map_err(|_| refusal("invalid decimal literal"))?;
            if !value.is_finite() || value.abs() > 2.0 {
                return Err(refusal("literal magnitude exceeds 2"));
            }
            if bytes.get(at) == Some(&b'f') {
                at += 1;
            }
            if bytes
                .get(at)
                .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
            {
                return Err(refusal("only decimal f32 literals are supported"));
            }
            continue;
        }
        match byte {
            b'(' => {
                nesting += 1;
                if nesting > MAX_NESTING {
                    return Err(refusal("source nesting exceeds 16"));
                }
            }
            b')' => {
                nesting = nesting
                    .checked_sub(1)
                    .ok_or_else(|| refusal("unbalanced parentheses"))?;
            }
            b'.' => member = true,
            b'+' | b'-' | b'*' | b',' => {}
            _ => return Err(refusal("unsupported punctuation or operator")),
        }
        at += 1;
    }
    if nesting != 0 || member || tokens == 0 {
        return Err(refusal("incomplete expression"));
    }
    Ok(())
}

fn float_type(module: &naga::Module, ty: Handle<naga::Type>, lanes: u8) -> bool {
    let f32_scalar = naga::Scalar {
        kind: naga::ScalarKind::Float,
        width: 4,
    };
    match &module.types[ty].inner {
        naga::TypeInner::Scalar(scalar) => lanes == 1 && *scalar == f32_scalar,
        naga::TypeInner::Vector { size, scalar } => *size as u8 == lanes && *scalar == f32_scalar,
        _ => false,
    }
}

fn check_module(module: &naga::Module, cursor: bool) -> Result<(), String> {
    if !module.constants.is_empty()
        || !module.overrides.is_empty()
        || !module.global_variables.is_empty()
        || !module.global_expressions.is_empty()
        || !module.entry_points.is_empty()
        || !module.diagnostic_filters.is_empty()
        || module.functions.len() != 1
    {
        return Err(refusal("only the fixed color function is allowed"));
    }
    let arguments: &[(&str, u8)] = if cursor {
        &[
            ("rgb", 3),
            ("uv", 2),
            ("progress", 1),
            ("p", 4),
            ("cursor", 2),
            ("cursor_available", 1),
        ]
    } else {
        &[("rgb", 3), ("uv", 2), ("progress", 1), ("p", 4)]
    };
    let (_, function) = module.functions.iter().next().expect("one function");
    if function.name.as_deref() != Some("ct_custom_color")
        || !function.local_variables.is_empty()
        || function.named_expressions.len() != arguments.len()
        || function.arguments.len() != arguments.len()
        || function.diagnostic_filter_leaf.is_some()
    {
        return Err(refusal("unexpected function declaration"));
    }
    // Naga names each fixed argument expression; no other named expression is
    // admitted. These names are not local variables or extra declarations.
    for (handle, name) in &function.named_expressions {
        let Expression::FunctionArgument(index) = function.expressions[*handle] else {
            return Err(refusal("unexpected named expression"));
        };
        if arguments.get(index as usize).map(|a| a.0) != Some(name.as_str()) {
            return Err(refusal("unexpected named argument"));
        }
    }
    for (argument, (name, lanes)) in function.arguments.iter().zip(arguments.iter().copied()) {
        if argument.name.as_deref() != Some(name)
            || argument.binding.is_some()
            || !float_type(module, argument.ty, lanes)
        {
            return Err(refusal("incorrect color-function arguments"));
        }
    }
    if !function
        .result
        .as_ref()
        .is_some_and(|result| result.binding.is_none() && float_type(module, result.ty, 3))
    {
        return Err(refusal("the color function must return vec3f"));
    }
    let mut returned = false;
    for statement in function.body.iter() {
        match statement {
            Statement::Emit(_) if !returned => {}
            Statement::Return { value: Some(_) } if !returned => returned = true,
            _ => return Err(refusal("only one returned expression is allowed")),
        }
    }
    if !returned || function.expressions.len() > MAX_NODES {
        return Err(refusal("missing return or more than 64 IR nodes"));
    }
    let mut bounds = Vec::<Bound>::with_capacity(function.expressions.len());
    for (_, expression) in function.expressions.iter() {
        let bound = expression_bound(module, expression, &bounds)?;
        if bound.depth > MAX_DEPTH {
            return Err(refusal("expression dependency depth exceeds 5"));
        }
        // The margin is deliberately much larger than f32 rounding error. It also
        // keeps every hidden arithmetic step of dot/mix far from overflow.
        if !bound.magnitude.is_finite() || bound.magnitude > f64::from(f32::MAX) / 16.0 {
            return Err(refusal("arithmetic cannot be bounded safely in f32"));
        }
        bounds.push(bound);
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Bound {
    depth: u8,
    magnitude: f64,
}

impl Bound {
    fn leaf(magnitude: f64) -> Self {
        Self {
            depth: 0,
            magnitude,
        }
    }

    fn operation(magnitude: f64, args: &[Self]) -> Self {
        Self {
            depth: 1 + args.iter().map(|a| a.depth).max().unwrap_or(0),
            // Covers the small number of rounded elementary operations per IR
            // node, including dot4 and either permitted implementation of mix.
            magnitude: magnitude * 1.00001 + 1e-37,
        }
    }
}

fn expression_bound(
    module: &naga::Module,
    expression: &Expression,
    previous: &[Bound],
) -> Result<Bound, String> {
    let get = |handle: Handle<Expression>| {
        previous
            .get(handle.index())
            .copied()
            .ok_or_else(|| refusal("nonpreceding expression dependency"))
    };
    Ok(match expression {
        Expression::Literal(Literal::F32(value)) if value.is_finite() && value.abs() <= 2.0 => {
            Bound::leaf(f64::from(value.abs()))
        }
        Expression::FunctionArgument(index @ 0..=5) => {
            Bound::leaf(if *index == 3 { 2.0 } else { 1.0 })
        }
        Expression::Splat { value, .. } => {
            let value = get(*value)?;
            Bound::operation(value.magnitude, &[value])
        }
        Expression::Swizzle { vector, .. } | Expression::AccessIndex { base: vector, .. } => {
            let value = get(*vector)?;
            Bound::operation(value.magnitude, &[value])
        }
        Expression::Compose { ty, components }
            if (2..=4).any(|lanes| float_type(module, *ty, lanes)) =>
        {
            let args = components
                .iter()
                .map(|&h| get(h))
                .collect::<Result<Vec<_>, _>>()?;
            let magnitude = args.iter().map(|a| a.magnitude).fold(0.0_f64, f64::max);
            Bound::operation(magnitude, &args)
        }
        Expression::Unary {
            op: naga::UnaryOperator::Negate,
            expr,
        } => {
            let value = get(*expr)?;
            Bound::operation(value.magnitude, &[value])
        }
        Expression::Binary { op, left, right } => {
            let (left, right) = (get(*left)?, get(*right)?);
            let magnitude = match op {
                BinaryOperator::Add | BinaryOperator::Subtract => left.magnitude + right.magnitude,
                BinaryOperator::Multiply => left.magnitude * right.magnitude,
                _ => return Err(refusal("unsupported arithmetic operation")),
            };
            Bound::operation(magnitude, &[left, right])
        }
        Expression::Math {
            fun,
            arg,
            arg1,
            arg2,
            arg3,
        } => {
            if arg3.is_some() {
                return Err(refusal("unexpected fourth math argument"));
            }
            let a = get(*arg)?;
            let b = arg1.map(get).transpose()?;
            let c = arg2.map(get).transpose()?;
            match (fun, b, c) {
                (MathFunction::Abs, None, None) => Bound::operation(a.magnitude, &[a]),
                (MathFunction::Min | MathFunction::Max, Some(b), None) => {
                    Bound::operation(a.magnitude.max(b.magnitude), &[a, b])
                }
                (MathFunction::Dot, Some(b), None) => {
                    Bound::operation(4.0 * a.magnitude * b.magnitude, &[a, b])
                }
                (MathFunction::Mix, Some(b), Some(c)) => Bound::operation(
                    a.magnitude * (1.0 + c.magnitude) + b.magnitude * c.magnitude,
                    &[a, b, c],
                ),
                (MathFunction::Sin | MathFunction::Cos, None, None) if a.magnitude <= 3.0 => {
                    // WGSL's finite absolute error bound applies within [-pi, pi].
                    Bound::operation(1.0 + 1.0 / 2048.0, &[a])
                }
                (MathFunction::Sin | MathFunction::Cos, None, None) => {
                    return Err(refusal(
                        "sin/cos input magnitude must be bounded by 3 radians",
                    ));
                }
                _ => return Err(refusal("unsupported math function or arity")),
            }
        }
        _ => return Err(refusal("unsupported IR node or folded literal")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admits_fixed_abi_color_math_and_swizzles() {
        for expression in [
            "rgb",
            "vec3f(0.25, 0.5, 1.0)",
            "mix(rgb, rgb.bgr, progress)",
            "rgb * p.x + vec3f(uv, 0.0)",
            "sin(rgb * 2.0) * 0.5 + vec3f(0.5)",
            "vec3f(dot(rgb, rgb))",
            "max(-rgb, min(rgb, abs(p.xyz)))",
            "vec3f(cos(progress))",
        ] {
            let function =
                color_function(expression).unwrap_or_else(|error| panic!("{expression}: {error}"));
            assert!(function.starts_with("fn ct_custom_color(rgb: vec3f, uv: vec2f, progress: f32, p: vec4f) -> vec3f { return "));
            assert!(function.contains(expression));
        }
    }

    #[test]
    fn refuses_capabilities_and_folded_source_bypasses() {
        for expression in [
            "rgb; return rgb",
            "rgb // hidden",
            "rgb /* hidden */",
            "rgb / 1.0",
            "vec3f(sqrt(1.0))",
            "vec3f(pow(1.0, 1.0))",
            "vec3f(f32(1))",
            "select(rgb, rgb, true)",
            "textureLoad(t, p, 0)",
            "rgb[0]",
            "rgb > rgb",
            "rgb & rgb",
            "vec3f(0x1p0)",
            "vec3f(1u)",
            "vec3f(2.000001)",
            "vec3f(1e300)",
            "vec3f(3.0 - 2.0)",
            "vec3f(2.0 * 2.0)",
            "vec3f()",
            "uv",
            "p",
            "rgb + α",
            "sin(rgb * 2.0 * 2.0)",
        ] {
            assert!(color_function(expression).is_err(), "{expression}");
        }
    }

    #[test]
    fn bounds_source_and_dependency_work_before_gpu_use() {
        assert!(color_function("sin(sin(sin(sin(sin(rgb)))))").is_ok());
        assert!(color_function("sin(sin(sin(sin(sin(sin(rgb))))))").is_err());
        assert!(color_function(&format!("{}rgb{}", "(".repeat(17), ")".repeat(17))).is_err());
        assert!(color_function(&" ".repeat(2049)).is_err());
        assert!(
            color_function(
                &std::iter::repeat_n("rgb", 100)
                    .collect::<Vec<_>>()
                    .join("+")
            )
            .is_err()
        );
        assert!(color_function("").is_err());
        assert!(color_function("rgb)").is_err());
    }

    #[test]
    fn recorded_cursor_requires_the_distinct_bounded_abi() {
        for source in [
            "vec3f(cursor, cursor_available)",
            "mix(rgb, vec3f(cursor, 0.0), cursor_available)",
        ] {
            assert!(color_function(source).is_err());
            assert!(cursor_color_function(source).is_ok());
        }
        for source in [
            "vec3f(cursor[0])",
            "vec3f(cursor_available / 1.0)",
            "vec3f(mouse, 1.0)",
            "textureLoad(t, p, 0)",
        ] {
            assert!(cursor_color_function(source).is_err());
        }
        assert_eq!(
            RecordedCursor::sample([0.0, 0.0], true),
            RecordedCursor {
                position: [0.0, 0.0],
                available: true
            }
        );
        for (position, available) in [
            ([f32::NAN, 0.0], true),
            ([1.01, 0.0], true),
            ([0.5, 0.5], false),
        ] {
            assert_eq!(
                RecordedCursor::sample(position, available),
                RecordedCursor::default()
            );
        }
    }
}
