//! Require new nullable selection fields without changing existing raw selection DTOs.
use super::SelectionCaption;
use serde::{Deserialize, Deserializer};

pub(super) fn required_caption<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<SelectionCaption, D::Error> {
    SelectionCaption::deserialize(deserializer)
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
    fn caption_selection_wire_requires_explicit_nullable_field_without_changing_raw_selection() {
        for caption in [json!(null), json!("1"), json!("18446744073709551615")] {
            let wire = json!({"command":"select_caption","caption":caption});
            let command: Command = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(serde_json::to_value(&command).unwrap(), wire);
            assert!(request(command).validate().is_ok());
        }
        assert_eq!(
            request(Command::SelectCaption {
                caption: SelectionCaption::Id(U64(0))
            })
            .validate()
            .unwrap_err()
            .code,
            Code::InvalidRequest
        );
        for wire in [
            json!({"command":"select_caption"}),
            json!({"command":"select_caption","caption":1}),
            json!({"command":"select_caption","caption":"01"}),
            json!({"command":"select_caption","caption":"-1"}),
            json!({"command":"select_caption","caption":"18446744073709551616"}),
            json!({"command":"select_caption","caption":null,"clip":"1"}),
            json!({"command":"select_caption","caption":"1","seek":true}),
        ] {
            assert!(serde_json::from_value::<Command>(wire).is_err());
        }
        let doc = DocumentRef {
            token: "owned".into(),
            instance: U64(1),
            epoch: U64(2),
            revision: U64(3),
            focus: vec![],
        };
        for caption in [SelectionCaption::None, SelectionCaption::Id(U64(1))] {
            let outcome = Outcome::CaptionSelected {
                document: doc.clone(),
                caption,
                changed: true,
            };
            let wire = serde_json::to_value(&outcome).unwrap();
            assert_eq!(wire["kind"], "caption_selected");
            assert!(wire.get("caption").is_some());
            assert_eq!(serde_json::from_value::<Outcome>(wire).unwrap(), outcome);
        }
        assert_eq!(
            serde_json::to_value(Outcome::CaptionSelected {
                document: doc.clone(),
                caption: SelectionCaption::None,
                changed: false
            })
            .unwrap()["caption"],
            json!(null)
        );
        for wire in [
            json!({"kind":"caption_selected","document":doc,"changed":false}),
            json!({"kind":"caption_selected","caption":null,"changed":false}),
            json!({"kind":"caption_selected","document":doc,"caption":null}),
            json!({"kind":"caption_selected","document":doc,"caption":1,"changed":true}),
        ] {
            assert!(serde_json::from_value::<Outcome>(wire).is_err());
        }
        let raw = json!({"clip_count":"0","caption":"0"});
        assert_eq!(
            serde_json::to_value(serde_json::from_value::<SelectionInfo>(raw.clone()).unwrap())
                .unwrap(),
            raw
        );
        assert_eq!(
            serde_json::to_value(SelectionCaption::Id(U64(0))).unwrap(),
            json!("0")
        );
        for tag in ["select_caption", "select_clips", "inspect"] {
            assert!(
                Capabilities::default()
                    .commands
                    .iter()
                    .any(|command| command == tag)
            );
        }
    }
}
