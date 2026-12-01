//! Required nullable range result; raw InspectionRange semantics stay unchanged.
use super::InspectionRange;
use serde::{Deserialize, Deserializer};

pub(super) fn required_range<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<InspectionRange>, D::Error> {
    Option::<InspectionRange>::deserialize(deserializer)
}

#[cfg(test)]
mod tests {
    use crate::automation::protocol::*;
    use serde_json::json;

    fn request(command: Command) -> Request {
        Request {
            version: API_VERSION,
            sequence: U64(1),
            document: None,
            command,
        }
    }

    #[test]
    fn view_range_wire_requires_ordered_exact_ticks_and_explicit_nullable_outcome() {
        for (start, end) in [(0, 1), (1, 2), (i64::MAX - 1, i64::MAX)] {
            let wire =
                json!({"command":"set_range","start":start.to_string(),"end":end.to_string()});
            let command: Command = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(serde_json::to_value(&command).unwrap(), wire);
            assert!(request(command).validate().is_ok());
        }
        for (start, end) in [(-1, 1), (0, -1), (0, 0), (2, 1), (i64::MIN, i64::MAX)] {
            assert_eq!(
                request(Command::SetRange {
                    start: I64(start),
                    end: I64(end)
                })
                .validate()
                .unwrap_err()
                .code,
                Code::InvalidRequest
            );
        }
        for wire in [
            json!({"command":"set_range","start":"0"}),
            json!({"command":"set_range","end":"1"}),
            json!({"command":"set_range","start":0,"end":"1"}),
            json!({"command":"set_range","start":"-0","end":"1"}),
            json!({"command":"set_range","start":"0","end":"01"}),
            json!({"command":"set_range","start":"0","end":"9223372036854775808"}),
            json!({"command":"set_range","start":"0","end":"1","time":"0"}),
            json!({"command":"clear_range","start":"0"}),
        ] {
            assert!(serde_json::from_value::<Command>(wire).is_err());
        }
        let clear: Command = serde_json::from_value(json!({"command":"clear_range"})).unwrap();
        assert!(request(clear).validate().is_ok());
        let doc = DocumentRef {
            token: "owned".into(),
            instance: U64(1),
            epoch: U64(2),
            revision: U64(3),
            focus: vec![],
        };
        for range in [
            None,
            Some(InspectionRange {
                start: I64(0),
                end: I64(1),
            }),
        ] {
            let outcome = Outcome::RangeChanged {
                document: doc.clone(),
                range,
                changed: true,
            };
            let wire = serde_json::to_value(&outcome).unwrap();
            assert!(wire.get("range").is_some());
            assert_eq!(wire["kind"], "range_changed");
            assert_eq!(serde_json::from_value::<Outcome>(wire).unwrap(), outcome);
        }
        assert_eq!(
            serde_json::to_value(Outcome::RangeChanged {
                document: doc.clone(),
                range: None,
                changed: false
            })
            .unwrap()["range"],
            json!(null)
        );
        for wire in [
            json!({"kind":"range_changed","document":doc,"changed":false}),
            json!({"kind":"range_changed","document":doc,"range":null}),
            json!({"kind":"range_changed","document":doc,"range":{"start":"0"},"changed":true}),
            json!({"kind":"range_changed","document":doc,"range":{"start":0,"end":"1"},"changed":true}),
        ] {
            assert!(serde_json::from_value::<Outcome>(wire).is_err());
        }
        let raw = InspectionRange {
            start: I64(i64::MIN),
            end: I64(i64::MAX),
        };
        assert_eq!(
            serde_json::from_value::<InspectionRange>(serde_json::to_value(raw).unwrap()).unwrap(),
            raw
        );
        for tag in ["set_range", "clear_range", "select_clips", "inspect"] {
            assert!(
                Capabilities::default()
                    .commands
                    .iter()
                    .any(|command| command == tag)
            );
        }
    }
}
