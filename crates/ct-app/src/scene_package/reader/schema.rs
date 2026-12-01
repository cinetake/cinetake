//! The 1.0 manifest schema as a table-driven check, without coercing input values.
//!
//! The members every kind shares and the media declarations are in `fields`; each
//! reader adds the shapes of its own kind.

use super::report::{Issue, Report};
use super::{
    Dialect, MAX_SAFE,
    json::{Parsed, child},
};
use serde_json::{Map, Value};
use std::collections::BTreeSet;

pub mod fields;
mod text;
pub use text::Token;

/// The members of one object, chosen from the object itself where a member such as
/// `kind` or `type` decides which others exist.
pub type Shape = fn(&Value) -> Members;
pub type Field = (&'static str, bool, Rule);

/// A constraint between the members of one object; returns whether it holds.
pub type Together = fn(&Map<String, Value>) -> bool;

pub struct Members {
    pub fields: Vec<Field>,
    pub closed: Closed,
    pub together: Option<Together>,
}

/// Whether a member outside `fields` violates the schema. In a newer minor version
/// such a member is ignored with a warning instead.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Closed {
    Yes,
    No,
    /// The deciding member is invalid. The published schema leaves such an object
    /// open, since the invalid member is already reported.
    Undecided,
}

impl Members {
    pub fn closed(fields: Vec<Field>) -> Self {
        Self {
            fields,
            closed: Closed::Yes,
            together: None,
        }
    }
    pub fn open(fields: Vec<Field>) -> Self {
        Self {
            closed: Closed::No,
            ..Self::closed(fields)
        }
    }
    pub fn undecided(fields: Vec<Field>) -> Self {
        Self {
            closed: Closed::Undecided,
            ..Self::closed(fields)
        }
    }
}

/// The value an animatable member holds, constant or per keyframe.
#[derive(Clone, Copy)]
pub enum Animated {
    Rect,
    Unit,
    Degrees,
    GainDb,
}

#[derive(Clone, Copy)]
pub enum Rule {
    Text(usize, usize),
    Token(Token),
    Int(u64, u64),
    /// An integer out of a fixed list.
    IntOf(&'static [u64]),
    /// Any JSON number from the first to the second bound, both included.
    Number(f64, f64),
    /// A number above the first bound and up to the second.
    Above(f64, f64),
    /// A number from the first bound to below the second.
    Below(f64, f64),
    Enum(&'static [&'static str]),
    Bool,
    Object(Shape),
    List(Shape, usize, usize),
    Strings(Token, usize, usize),
    Stream,
    Extensions,
    /// One of the eight canvas frame rates, with no other member.
    CanvasRate,
    /// A constant or a non-empty list of keyframes `{ t, value, easing? }`.
    Animated(Animated),
    /// The half-open UTF-8 byte range `[from, to]` of a word.
    ByteRange,
    /// Required to exist where the schema says nothing about its value.
    Any,
}

pub const TIME: Rule = Rule::Int(0, MAX_SAFE);
pub const DURATION: Rule = Rule::Int(1, MAX_SAFE);
pub const UNIT: Rule = Rule::Number(0.0, 1.0);

/// The canvas frame rates of format version 1 (spec 7.3).
pub const CANVAS_RATES: [(u64, u64); 8] = [
    (24000, 1001),
    (24, 1),
    (25, 1),
    (30000, 1001),
    (30, 1),
    (50, 1),
    (60000, 1001),
    (60, 1),
];

pub fn validate(parsed: &Parsed, newer: bool, root: Shape, dialect: Dialect, report: &mut Report) {
    let mut context = Context {
        newer,
        dialect,
        report,
    };
    context.object(&parsed.value, "", root);
}

struct Context<'a> {
    newer: bool,
    dialect: Dialect,
    report: &'a mut Report,
}
impl Context<'_> {
    fn fail(&mut self, at: &str, message: &str) {
        self.report.push(Issue::error("SCH-001", at, message));
    }
    fn object(&mut self, value: &Value, at: &str, shape: Shape) {
        let Some(object) = value.as_object() else {
            self.fail(at, "Expected an object.");
            return;
        };
        let members = shape(value);
        for (name, required, rule) in &members.fields {
            let pointer = child(at, name);
            match object.get(*name) {
                Some(value) => self.rule(value, &pointer, *rule),
                None if *required => self.fail(&pointer, "Required member is absent."),
                None => {}
            }
        }
        if members.together.is_some_and(|holds| !holds(object)) {
            self.fail(at, "Members exclude or require each other.");
        }
        let closed = match members.closed {
            Closed::Yes => true,
            Closed::No => false,
            Closed::Undecided => self.dialect == Dialect::ShotlistMeta1,
        };
        if !closed {
            return;
        }
        for name in object
            .keys()
            .filter(|name| !members.fields.iter().any(|field| field.0 == name.as_str()))
        {
            let pointer = child(at, name);
            if self.newer {
                self.report.push(Issue::warning(
                    "SCH-002",
                    &pointer,
                    "Unknown newer-minor member is ignored.",
                ));
            } else {
                self.fail(&pointer, "Unknown member in format 1.0.");
            }
        }
    }
    fn rule(&mut self, value: &Value, at: &str, rule: Rule) {
        match rule {
            Rule::Text(min, max) => {
                if !value
                    .as_str()
                    .is_some_and(|s| (min..=max).contains(&s.chars().count()))
                {
                    self.fail(at, "String has an invalid code-point length.");
                }
            }
            Rule::Token(token) => {
                if !value.as_str().is_some_and(|s| text::valid(token, s)) {
                    self.fail(at, "String does not match the field grammar.");
                }
            }
            Rule::Int(min, max) => self.integer(value, at, |n| (min..=max).contains(&n)),
            Rule::IntOf(allowed) => self.integer(value, at, |n| allowed.contains(&n)),
            Rule::Number(min, max) => self.number(value, at, |n| min <= n && n <= max),
            Rule::Above(min, max) => self.number(value, at, |n| min < n && n <= max),
            Rule::Below(min, max) => self.number(value, at, |n| min <= n && n < max),
            Rule::Enum(allowed) => {
                if !value.as_str().is_some_and(|s| allowed.contains(&s)) {
                    self.fail(at, "Unknown or invalid enumeration value.");
                }
            }
            Rule::Bool => {
                if !value.is_boolean() {
                    self.fail(at, "Expected a boolean.");
                }
            }
            Rule::Object(shape) => self.object(value, at, shape),
            Rule::List(shape, min, max) => {
                let Some(array) = value.as_array() else {
                    self.fail(at, "Expected an array.");
                    return;
                };
                if !(min..=max).contains(&array.len()) {
                    self.fail(at, "Invalid array length.");
                }
                for (i, value) in array.iter().enumerate() {
                    self.object(value, &child(at, &i.to_string()), shape);
                }
            }
            Rule::Strings(token, min, max) => {
                let Some(array) = value.as_array() else {
                    self.fail(at, "Expected an array.");
                    return;
                };
                if !(min..=max).contains(&array.len()) {
                    self.fail(at, "Invalid array length.");
                }
                let mut seen = BTreeSet::new();
                for (i, value) in array.iter().enumerate() {
                    let pointer = child(at, &i.to_string());
                    self.rule(value, &pointer, Rule::Token(token));
                    // Sequence frames need not be unique; feature/reason lists must be.
                    if !matches!(token, Token::Path)
                        && value.as_str().is_some_and(|s| !seen.insert(s))
                    {
                        self.fail(&pointer, "Duplicate array value.");
                    }
                }
            }
            Rule::Stream => {
                if value.as_str() != Some("video") {
                    self.rule(value, at, Rule::Int(0, 6));
                }
            }
            Rule::Extensions => {
                let Some(object) = value.as_object() else {
                    self.fail(at, "Expected extension namespaces.");
                    return;
                };
                if object.len() > 64 {
                    self.fail(at, "Too many extension namespaces.");
                }
                for name in object.keys() {
                    let pointer = child(at, name);
                    if !text::valid(Token::Namespace, name) {
                        self.fail(&pointer, "Invalid extension namespace.");
                    } else if self.dialect == Dialect::ShotlistMeta1 {
                        self.report.push(Issue::warning(
                            "SCH-002",
                            &pointer,
                            "Descriptive extension namespace is ignored.",
                        ));
                    }
                }
            }
            Rule::CanvasRate => {
                self.object(value, at, fields::rational);
                // An enumeration of whole objects: a further member fails it even
                // where a newer minor version would otherwise ignore that member.
                let listed = value.as_object().is_some_and(|rate| {
                    rate.len() == 2
                        && CANVAS_RATES.iter().any(|&(num, den)| {
                            rate.get("num").and_then(Value::as_f64) == Some(num as f64)
                                && rate.get("den").and_then(Value::as_f64) == Some(den as f64)
                        })
                });
                if !listed {
                    self.fail(
                        at,
                        "Canvas frame rate is not one of the eight permitted rates.",
                    );
                }
            }
            Rule::Animated(kind) => match value {
                Value::Array(keyframes) => {
                    if !(1..=100_000).contains(&keyframes.len()) {
                        self.fail(at, "Invalid array length.");
                    }
                    for (i, keyframe) in keyframes.iter().enumerate() {
                        self.object(keyframe, &child(at, &i.to_string()), kind.keyframe());
                    }
                }
                constant => self.rule(constant, at, kind.value()),
            },
            Rule::ByteRange => {
                let Some(range) = value.as_array() else {
                    self.fail(at, "Expected a byte range.");
                    return;
                };
                if range.len() != 2 {
                    self.fail(at, "A byte range has exactly two integers.");
                }
                for (i, (bound, lowest)) in range.iter().zip([0, 1]).enumerate() {
                    let rule = Rule::Int(lowest, 65535 + lowest);
                    self.rule(bound, &child(at, &i.to_string()), rule);
                }
            }
            Rule::Any => {}
        }
    }
    fn number(&mut self, value: &Value, at: &str, allowed: impl Fn(f64) -> bool) {
        // Every admitted number token is within the exact integer range, so the
        // binary64 value compares exactly.
        if !value.as_f64().is_some_and(allowed) {
            self.fail(at, "Number outside the allowed range.");
        }
    }
    fn integer(&mut self, value: &Value, at: &str, allowed: impl Fn(u64) -> bool) {
        // The strict parser deliberately stores every fraction/exponent
        // token as Number::from_f64, including 1.0 and positive underflow.
        let spelled = value.as_number().is_some_and(serde_json::Number::is_f64);
        // The reference reports the spelling only for a token whose value is
        // an integer, and its range like that of any other integer.
        let integer = if spelled {
            let whole = value.as_f64().filter(|n| n.fract() == 0.0);
            if whole.is_some() {
                self.spelling(at);
            }
            whole.filter(|n| *n >= 0.0).map(|n| n as u64)
        } else {
            value.as_u64()
        };
        if !integer.is_some_and(allowed) {
            self.fail(at, "Integer outside the allowed range.");
        }
    }
    fn spelling(&mut self, at: &str) {
        self.report.push(Issue::error(
            "JSON-012",
            at,
            "Integer field requires a plain integer literal.",
        ));
    }
}
