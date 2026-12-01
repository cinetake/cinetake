//! Shapes every kind shares: the common root members, media declarations, the
//! canvas and the value types of animatable members.

use super::{Animated, DURATION, Field, Members, Rule, Shape, TIME, Token};
use crate::scene_package::reader::MAX_SAFE;
use serde_json::Value;

const ID: Rule = Rule::Token(Token::Id);
const PATH: Rule = Rule::Token(Token::Path);
const LANGUAGE: Rule = Rule::Token(Token::Language);
const TITLE: Rule = Rule::Text(1, 512);
const EASING: Rule = Rule::Enum(&["linear", "easeIn", "easeOut", "easeInOut", "hold"]);

/// The members of every kind. A root shape of one kind starts from these.
pub fn common_fields() -> Vec<Field> {
    use Rule::{Enum, List, Object, Strings};
    vec![
        ("format", true, Enum(&["scene-package"])),
        ("version", true, Rule::Token(Token::Version)),
        (
            "kind",
            true,
            Enum(&["shotlist", "project", "takes", "recording"]),
        ),
        ("id", true, ID),
        ("createdAt", true, Rule::Token(Token::DateTime)),
        ("generator", true, Object(generator)),
        ("language", false, LANGUAGE),
        ("requiredFeatures", true, Strings(Token::Feature, 0, 256)),
        ("optionalFeatures", true, Strings(Token::Feature, 0, 256)),
        ("files", true, List(file, 0, 9999)),
        ("media", false, List(media, 0, 9999)),
        ("extensions", false, Rule::Extensions),
    ]
}

/// The root of a kind this reader does not read: only the common members are
/// checked, and nothing is said about the others.
pub fn common(_: &Value) -> Members {
    Members::open(common_fields())
}

pub fn generator(_: &Value) -> Members {
    Members::closed(vec![
        ("name", true, Rule::Text(1, 128)),
        ("version", true, Rule::Text(1, 64)),
    ])
}

pub fn file(_: &Value) -> Members {
    Members::closed(vec![
        ("path", true, PATH),
        ("bytes", true, Rule::Int(0, MAX_SAFE)),
        ("sha256", true, Rule::Token(Token::Sha256)),
    ])
}

pub fn origin(_: &Value) -> Members {
    Members::closed(vec![
        ("projectRef", true, ID),
        ("revision", true, Rule::Token(Token::Revision)),
    ])
}

/// The canvas with its rates as ranges; `semantic::canvas_rates` then names the
/// permitted ones.
pub fn canvas(_: &Value) -> Members {
    canvas_with(Rule::Object(rational), Rule::Int(44100, 48000))
}

/// The canvas with its rates enumerated, as the published schema has them.
pub fn canvas_enumerated(_: &Value) -> Members {
    canvas_with(Rule::CanvasRate, Rule::IntOf(&[44100, 48000]))
}

fn canvas_with(frame_rate: Rule, sample_rate: Rule) -> Members {
    Members::closed(vec![
        ("width", true, Rule::Int(16, 8192)),
        ("height", true, Rule::Int(16, 8192)),
        ("frameRate", true, frame_rate),
        ("sampleRate", true, sample_rate),
    ])
}

pub fn rational(_: &Value) -> Members {
    Members::closed(vec![
        ("num", true, Rule::Int(1, 1_000_000)),
        ("den", true, Rule::Int(1, 1_000_000)),
    ])
}

pub fn rights(_: &Value) -> Members {
    Members::closed(vec![
        ("redistributable", true, Rule::Bool),
        ("license", true, TITLE),
        ("source", true, Rule::Text(1, 2048)),
        ("attribution", false, Rule::Text(1, 2048)),
        ("licensePath", false, PATH),
    ])
}

pub fn provenance(_: &Value) -> Members {
    Members::closed(vec![
        (
            "status",
            true,
            Rule::Enum(&["synthetic", "declaredNonSynthetic", "unknown"]),
        ),
        ("reasons", true, Rule::Strings(Token::Reason, 0, 32)),
        ("assertedBy", false, Rule::Object(asserted_by)),
        ("segments", false, Rule::List(segment, 1, 100000)),
        ("segmentsComplete", false, Rule::Bool),
    ])
}

fn asserted_by(_: &Value) -> Members {
    Members::closed(vec![
        ("kind", true, Rule::Enum(&["generator", "user"])),
        ("name", true, TITLE),
    ])
}

fn segment(_: &Value) -> Members {
    Members::closed(vec![
        ("stream", true, Rule::Stream),
        ("start", true, TIME),
        ("duration", true, DURATION),
        ("reasons", true, Rule::Strings(Token::Reason, 1, 32)),
    ])
}

fn audio_stream(_: &Value) -> Members {
    Members::closed(vec![
        ("sampleRate", true, Rule::Int(8000, 192000)),
        ("channels", true, Rule::Int(1, 2)),
        ("language", false, LANGUAGE),
    ])
}

pub fn media(value: &Value) -> Members {
    use Rule::{Bool, Int, List, Object, Strings};
    let mut fields = vec![
        ("id", true, ID),
        (
            "kind",
            true,
            Rule::Enum(&["video", "audio", "image", "imageSequence", "font"]),
        ),
        ("name", false, TITLE),
        ("provenance", true, Object(provenance)),
        ("rights", true, Object(rights)),
        ("extensions", false, Rule::Extensions),
    ];
    match value["kind"].as_str() {
        Some("video") => fields.extend([
            ("path", true, PATH),
            ("width", true, Int(1, 8192)),
            ("height", true, Int(1, 8192)),
            ("duration", true, DURATION),
            ("frameRate", true, Object(rational)),
            ("audioStreams", true, List(audio_stream, 0, 7)),
        ]),
        Some("audio") => fields.extend([
            ("path", true, PATH),
            ("duration", true, DURATION),
            ("sampleRate", true, Int(8000, 192000)),
            ("channels", true, Int(1, 2)),
            ("language", false, LANGUAGE),
        ]),
        Some("image") => fields.extend([
            ("path", true, PATH),
            ("width", true, Int(1, 8192)),
            ("height", true, Int(1, 8192)),
            ("hasAlpha", true, Bool),
        ]),
        Some("imageSequence") => fields.extend([
            ("frames", true, Strings(Token::Path, 1, 9999)),
            ("width", true, Int(1, 8192)),
            ("height", true, Int(1, 8192)),
            ("frameRate", true, Object(rational)),
            ("hasAlpha", true, Bool),
        ]),
        Some("font") => fields.extend([
            ("path", true, PATH),
            ("family", true, TITLE),
            ("licensePath", true, PATH),
        ]),
        _ => return Members::undecided(fields),
    }
    Members::closed(fields)
}

/// `{ x, y, w, h }` in pixels, with a positive size.
pub fn rect(_: &Value) -> Members {
    const EXTENT: f64 = 1_000_000.0;
    Members::closed(vec![
        ("x", true, Rule::Number(-EXTENT, EXTENT)),
        ("y", true, Rule::Number(-EXTENT, EXTENT)),
        ("w", true, Rule::Above(0.0, EXTENT)),
        ("h", true, Rule::Above(0.0, EXTENT)),
    ])
}

pub const DEGREES: Rule = Rule::Number(-36000.0, 36000.0);
pub const GAIN_DB: Rule = Rule::Number(-1000.0, 48.0);

impl Animated {
    /// The rule of the value itself, as a constant and inside a keyframe.
    pub(in crate::scene_package::reader) fn value(self) -> Rule {
        match self {
            Animated::Rect => Rule::Object(rect),
            Animated::Unit => super::UNIT,
            Animated::Degrees => DEGREES,
            Animated::GainDb => GAIN_DB,
        }
    }
    pub(in crate::scene_package::reader) fn keyframe(self) -> Shape {
        match self {
            Animated::Rect => |_| keyframe(Animated::Rect),
            Animated::Unit => |_| keyframe(Animated::Unit),
            Animated::Degrees => |_| keyframe(Animated::Degrees),
            Animated::GainDb => |_| keyframe(Animated::GainDb),
        }
    }
}

fn keyframe(kind: Animated) -> Members {
    Members::closed(vec![
        ("t", true, TIME),
        ("value", true, kind.value()),
        ("easing", false, EASING),
    ])
}
