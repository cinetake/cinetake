//! The members of a shotlist package beyond those every kind shares.

use crate::scene_package::reader::{
    MAX_SAFE,
    schema::{
        DURATION, Members, Rule, Token,
        fields::{canvas, common_fields, origin},
    },
};
use serde_json::Value;

const ID: Rule = Rule::Token(Token::Id);
const TITLE: Rule = Rule::Text(1, 512);
const LONG: Rule = Rule::Text(1, 32768);
const COUNT: Rule = Rule::Int(0, MAX_SAFE);

pub(super) fn root(_: &Value) -> Members {
    let mut fields = common_fields();
    fields.extend([
        ("origin", true, Rule::Object(origin)),
        ("canvas", true, Rule::Object(canvas)),
        ("scenes", false, Rule::List(scene, 0, 100000)),
        ("shots", true, Rule::List(shot, 1, 100000)),
    ]);
    Members::closed(fields)
}

fn scene(_: &Value) -> Members {
    Members::closed(vec![
        ("id", true, ID),
        ("order", true, COUNT),
        ("title", false, TITLE),
        ("extensions", false, Rule::Extensions),
    ])
}

fn shot(_: &Value) -> Members {
    Members::closed(vec![
        ("id", true, ID),
        ("sceneId", false, ID),
        ("order", true, COUNT),
        ("revision", true, Rule::Token(Token::Revision)),
        ("title", true, TITLE),
        ("instruction", true, LONG),
        ("targetDuration", false, DURATION),
        ("narrationText", false, LONG),
        ("referenceMediaId", false, ID),
        ("extensions", false, Rule::Extensions),
    ])
}
