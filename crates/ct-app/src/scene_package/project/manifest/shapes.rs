//! The members of a project package beyond those every kind shares
//! (schema 1.0: `Timeline`, `Track`, items, transitions, captions, transcripts).

use crate::scene_package::reader::schema::{
    Animated, DURATION, Members, Rule, TIME, Token, UNIT,
    fields::{GAIN_DB, canvas_enumerated, common_fields, origin, rational},
};
use serde_json::{Map, Value};

const ID: Rule = Rule::Token(Token::Id);
const LANGUAGE: Rule = Rule::Token(Token::Language);
const COLOR: Rule = Rule::Token(Token::Color);
const DATE_TIME: Rule = Rule::Token(Token::DateTime);
const TITLE: Rule = Rule::Text(1, 512);
const HINT: Rule = Rule::Text(1, 1024);
const REVIEW: Rule = Rule::Enum(&["yes", "no", "unreviewed"]);
const TIMING_SOURCE: Rule = Rule::Enum(&[
    "synthesis",
    "alignment",
    "recognition",
    "manual",
    "estimated",
]);
const MODE: Rule = Rule::Enum(&["stillFrame", "preroll"]);

pub(super) fn root(_: &Value) -> Members {
    let mut fields = common_fields();
    fields.extend([
        ("origin", true, Rule::Object(origin)),
        ("disclosure", true, Rule::Object(disclosure)),
        ("canvas", true, Rule::Object(canvas_enumerated)),
        ("timeline", true, Rule::Object(timeline)),
        ("transcripts", false, Rule::List(transcript, 0, 100000)),
    ]);
    Members::closed(fields)
}

fn disclosure(_: &Value) -> Members {
    Members::closed(vec![
        ("deepfake", true, REVIEW),
        ("platformFlags", true, Rule::Object(platform_flags)),
        ("reviewedBy", false, Rule::Object(reviewed_by)),
    ])
}
fn platform_flags(_: &Value) -> Members {
    Members::closed(vec![("youtubeGenAi", true, REVIEW)])
}
fn reviewed_by(_: &Value) -> Members {
    Members::closed(vec![("name", true, TITLE), ("reviewedAt", true, DATE_TIME)])
}

fn timeline(_: &Value) -> Members {
    Members::closed(vec![
        ("duration", true, DURATION),
        ("tracks", true, Rule::List(track, 1, 256)),
        ("captionTracks", false, Rule::List(caption_track, 0, 64)),
        ("chapters", false, Rule::List(chapter, 0, 100000)),
        ("markers", false, Rule::List(marker, 0, 100000)),
        ("scenes", false, Rule::List(scene, 0, 100000)),
        ("shots", false, Rule::List(shot, 0, 100000)),
        ("renderMediaId", false, ID),
        ("loudness", false, Rule::Object(loudness)),
    ])
}

fn track(value: &Value) -> Members {
    let mut fields = vec![
        ("id", true, ID),
        ("kind", true, Rule::Enum(&["video", "audio"])),
        ("name", false, TITLE),
        ("language", false, LANGUAGE),
        ("extensions", false, Rule::Extensions),
    ];
    match value["kind"].as_str() {
        Some("video") => fields.extend([
            ("role", true, Rule::Enum(&["base", "overlay"])),
            ("hidden", false, Rule::Bool),
            ("items", true, Rule::List(visual_item, 0, 100000)),
            ("transitions", false, Rule::List(transition, 0, 100000)),
        ]),
        Some("audio") => fields.extend([
            ("role", true, Rule::Enum(&["narration", "music", "effects"])),
            ("muted", false, Rule::Bool),
            ("gainDb", false, GAIN_DB),
            ("items", true, Rule::List(audio_item, 0, 100000)),
        ]),
        // Without a kind the schema knows the roles of both and nothing about items.
        _ => {
            fields.extend([
                (
                    "role",
                    true,
                    Rule::Enum(&["base", "overlay", "narration", "music", "effects"]),
                ),
                ("items", true, Rule::Any),
            ]);
            return Members::undecided(fields);
        }
    }
    Members::closed(fields)
}

fn visual_item(_: &Value) -> Members {
    Members::closed(vec![
        ("id", true, ID),
        ("mediaId", true, ID),
        ("start", true, TIME),
        ("duration", true, DURATION),
        ("sourceIn", false, TIME),
        ("fit", false, Rule::Enum(&["cover", "contain", "stretch"])),
        ("sourceRect", false, Rule::Animated(Animated::Rect)),
        ("opacity", false, Rule::Animated(Animated::Unit)),
        ("rect", false, Rule::Animated(Animated::Rect)),
        ("rotation", false, Rule::Animated(Animated::Degrees)),
        ("mask", false, Rule::Object(mask)),
        ("playback", false, Rule::Object(playback)),
        ("sceneId", false, ID),
        ("shotId", false, ID),
        ("hint", false, HINT),
        ("extensions", false, Rule::Extensions),
    ])
}

fn audio_item(_: &Value) -> Members {
    Members::closed(vec![
        ("id", true, ID),
        ("mediaId", true, ID),
        ("start", true, TIME),
        ("duration", true, DURATION),
        ("sourceIn", false, TIME),
        ("audioStream", false, Rule::Int(0, 6)),
        ("gainDb", false, Rule::Animated(Animated::GainDb)),
        ("fadeIn", false, DURATION),
        ("fadeOut", false, DURATION),
        ("muted", false, Rule::Bool),
        ("sceneId", false, ID),
        ("shotId", false, ID),
        ("hint", false, HINT),
        ("extensions", false, Rule::Extensions),
    ])
}

fn mask(value: &Value) -> Members {
    let kind = (
        "type",
        true,
        Rule::Enum(&["none", "roundedRect", "ellipse"]),
    );
    match value["type"].as_str() {
        Some("none" | "ellipse") => Members::closed(vec![kind]),
        Some("roundedRect") => {
            Members::closed(vec![kind, ("radius", true, Rule::Number(0.0, 8192.0))])
        }
        _ => Members::undecided(vec![kind]),
    }
}

fn playback(_: &Value) -> Members {
    Members::closed(vec![
        ("speed", false, Rule::Object(rational)),
        ("reverse", false, Rule::Bool),
        ("holdLastFrame", false, Rule::Bool),
    ])
}

/// A transition type this version does not know is valid as a schema matter and
/// keeps whatever members its feature gave it (spec 12.4); SEM-024 decides.
fn transition(value: &Value) -> Members {
    let mut fields = vec![
        ("id", true, ID),
        ("type", true, Rule::Token(Token::Open(64))),
        ("fromItem", true, ID),
        ("toItem", true, ID),
    ];
    let directions: &'static [&'static str] = match value["type"].as_str() {
        Some("fadeThroughBlack") => {
            fields.extend([
                ("outDuration", true, DURATION),
                ("inDuration", true, DURATION),
            ]);
            return Members::closed(fields);
        }
        Some("crossfade") => &[],
        Some("slide" | "wipe") => &["left", "right", "up", "down"],
        Some("iris") => &["open", "close"],
        Some("clockWipe") => &["clockwise", "counterClockwise"],
        _ => return Members::open(fields),
    };
    fields.extend([("duration", true, DURATION), ("mode", true, MODE)]);
    if !directions.is_empty() {
        fields.push(("direction", true, Rule::Enum(directions)));
    }
    Members::closed(fields)
}

fn caption_track(_: &Value) -> Members {
    Members::closed(vec![
        ("id", true, ID),
        ("name", false, TITLE),
        ("language", true, LANGUAGE),
        ("wordTimingSource", false, TIMING_SOURCE),
        ("style", true, Rule::Object(caption_style)),
        ("cues", true, Rule::List(cue, 0, 100000)),
    ])
}

fn caption_style(_: &Value) -> Members {
    Members::closed(vec![
        ("fontMediaId", false, ID),
        ("sizeFraction", true, Rule::Above(0.0, 0.5)),
        ("bottomFraction", true, Rule::Below(0.0, 1.0)),
        ("maxWidthFraction", true, Rule::Above(0.0, 1.0)),
        ("textColor", true, COLOR),
        ("outlineColor", false, COLOR),
        ("outlineWidth", false, Rule::Number(0.0, 0.05)),
        ("background", false, Rule::Object(caption_background)),
        ("shadowOpacity", false, UNIT),
        ("wordEmphasis", false, Rule::Token(Token::Open(32))),
        ("highlightColor", false, COLOR),
        ("presetHint", false, TITLE),
    ])
}

/// Like a transition type, an unknown background type keeps its own members.
fn caption_background(value: &Value) -> Members {
    let kind = ("type", true, Rule::Token(Token::Open(32)));
    match value["type"].as_str() {
        Some("none") => Members::closed(vec![kind]),
        Some("perLine" | "block" | "bar") => Members::closed(vec![
            kind,
            ("color", true, COLOR),
            ("opacity", true, UNIT),
            ("padding", true, Rule::Number(0.0, 0.5)),
            ("cornerRadius", true, Rule::Number(0.0, 0.5)),
        ]),
        _ => Members::open(vec![kind]),
    }
}

fn cue(_: &Value) -> Members {
    Members::closed(vec![
        ("id", false, ID),
        ("start", true, TIME),
        ("end", true, TIME),
        ("text", true, Rule::Text(1, 4096)),
        ("words", false, Rule::List(word, 1, 100000)),
    ])
}

fn word(_: &Value) -> Members {
    /// An interval has both ends, and a word is timed by an interval or a point.
    fn timing(word: &Map<String, Value>) -> bool {
        let has = |name| word.contains_key(name);
        has("start") == has("end") && !(has("at") && has("start"))
    }
    Members {
        together: Some(timing),
        ..Members::closed(vec![
            ("id", false, ID),
            ("bytes", true, Rule::ByteRange),
            ("text", false, Rule::Text(1, 512)),
            ("start", false, TIME),
            ("end", false, TIME),
            ("at", false, TIME),
            ("confidence", false, UNIT),
        ])
    }
}

fn transcript(_: &Value) -> Members {
    Members::closed(vec![
        ("id", true, ID),
        ("revision", false, Rule::Token(Token::Revision)),
        ("mediaId", true, ID),
        ("audioStream", true, Rule::Int(0, 6)),
        ("language", true, LANGUAGE),
        ("wordTimingSource", false, TIMING_SOURCE),
        ("generator", false, Rule::Object(transcript_generator)),
        ("alignment", false, Rule::Object(transcript_alignment)),
        ("textEdited", false, Rule::Bool),
        ("cues", true, Rule::List(cue, 0, 100000)),
    ])
}
fn transcript_generator(_: &Value) -> Members {
    Members::closed(vec![
        ("name", true, Rule::Text(1, 128)),
        ("version", true, Rule::Text(1, 64)),
        ("model", false, Rule::Text(1, 256)),
    ])
}
fn transcript_alignment(_: &Value) -> Members {
    Members::closed(vec![
        ("name", true, Rule::Text(1, 128)),
        ("version", true, Rule::Text(1, 64)),
    ])
}

fn chapter(_: &Value) -> Members {
    Members::closed(vec![
        ("id", true, ID),
        ("start", true, TIME),
        ("title", true, TITLE),
    ])
}
fn marker(_: &Value) -> Members {
    Members::closed(vec![
        ("id", true, ID),
        ("time", true, TIME),
        ("label", true, TITLE),
    ])
}
fn scene(_: &Value) -> Members {
    Members::closed(vec![
        ("id", true, ID),
        ("start", true, TIME),
        ("duration", true, DURATION),
        ("title", false, TITLE),
        ("extensions", false, Rule::Extensions),
    ])
}
fn shot(_: &Value) -> Members {
    Members::closed(vec![
        ("id", true, ID),
        ("sceneId", false, ID),
        ("start", true, TIME),
        ("duration", true, DURATION),
        ("title", false, TITLE),
        ("extensions", false, Rule::Extensions),
    ])
}
fn loudness(_: &Value) -> Members {
    Members::closed(vec![
        ("integratedLufs", true, Rule::Number(-70.0, -5.0)),
        ("truePeakDbtp", true, Rule::Number(-9.0, 0.0)),
        ("loudnessRange", true, Rule::Number(1.0, 50.0)),
    ])
}
