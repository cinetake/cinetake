//! Explicit trim edge only; no model edge, frame alias or implicit default.
use serde::{Deserialize, Deserializer, Serialize, de};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipTrimEdge {
    Start,
    End,
}

impl<'de> Deserialize<'de> for ClipTrimEdge {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match String::deserialize(deserializer)?.as_str() {
            "start" => Ok(Self::Start),
            "end" => Ok(Self::End),
            value => Err(de::Error::unknown_variant(value, &["start", "end"])),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::protocol::{
        API_VERSION, Capabilities, Code, Command, Edit, EditResult, I64, Request, U64,
    };
    use serde_json::json;

    #[test]
    fn trim_clip_wire_is_explicit_canonical_bounded_and_keeps_exact_requested_ticks() {
        for (edge, literal) in [(ClipTrimEdge::Start, "start"), (ClipTrimEdge::End, "end")] {
            for time in [0, i64::MAX] {
                let wire = json!({"edit":"trim_clip","clip":u64::MAX.to_string(),"edge":literal,"time":time.to_string()});
                let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
                assert_eq!(
                    edit,
                    Edit::TrimClip {
                        clip: U64(u64::MAX),
                        edge,
                        time: I64(time),
                    }
                );
                assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
                let request = Request {
                    version: API_VERSION,
                    sequence: U64(1),
                    document: None,
                    command: Command::EditBatch {
                        operations: vec![edit],
                    },
                };
                let original = request.clone();
                assert!(request.validate().is_ok());
                assert_eq!(request, original, "validation never rewrites desired ticks");
                let result = EditResult::TrimClip {
                    clip: U64(u64::MAX),
                    time: I64(time),
                };
                let result_wire =
                    json!({"edit":"trim_clip","clip":u64::MAX.to_string(),"time":time.to_string()});
                assert_eq!(serde_json::to_value(&result).unwrap(), result_wire);
                assert_eq!(
                    serde_json::from_value::<EditResult>(result_wire).unwrap(),
                    result
                );
            }
        }
        for invalid in [
            json!({"edit":"trim_clip","edge":"start","time":"0"}),
            json!({"edit":"trim_clip","clip":"1","time":"0"}),
            json!({"edit":"trim_clip","clip":"1","edge":"end"}),
            json!({"edit":"trim_clip","clip":1,"edge":"end","time":"0"}),
            json!({"edit":"trim_clip","clip":"1","edge":"Start","time":"0"}),
            json!({"edit":"trim_clip","clip":"1","edge":" start ","time":"0"}),
            json!({"edit":"trim_clip","clip":"1","edge":"start end","time":"0"}),
            json!({"edit":"trim_clip","clip":"1","edge":{"start":null},"time":"0"}),
            json!({"edit":"trim_clip","clip":"1","edge":null,"time":"0"}),
            json!({"edit":"trim_clip","clip":"1","edge":"start","time":0}),
            json!({"edit":"trim_clip","clip":"1","edge":"end","time":"00"}),
            json!({"edit":"trim_clip","clip":"1","edge":"end","time":"-0"}),
            json!({"edit":"trim_clip","clip":"1","edge":"end","time":"+1"}),
            json!({"edit":"trim_clip","clip":"1","edge":"end","time":"1.0"}),
            json!({"edit":"trim_clip","clip":"1","edge":"end","time":"9223372036854775808"}),
            json!({"edit":"trim_clip","clip":"1","edge":"start","frame":"0"}),
            json!({"edit":"trim_clip","clip":"1","edge":"end","time":"0","path":"unapproved"}),
        ] {
            assert!(serde_json::from_value::<Edit>(invalid).is_err());
        }
        assert!(
            serde_json::from_str::<Edit>(
                r#"{"edit":"trim_clip","clip":"1","edge":"start","edge":"end","time":"0"}"#
            )
            .is_err()
        );
        let negative = Request {
            version: API_VERSION,
            sequence: U64(1),
            document: None,
            command: Command::EditBatch {
                operations: vec![Edit::TrimClip {
                    clip: U64(1),
                    edge: ClipTrimEdge::Start,
                    time: I64(-1),
                }],
            },
        };
        let original = negative.clone();
        assert_eq!(negative.validate().unwrap_err().code, Code::InvalidEdit);
        assert_eq!(negative, original);
        assert!(
            Capabilities::default()
                .batch_edits
                .iter()
                .any(|edit| edit == "trim_clip")
        );
    }
}
