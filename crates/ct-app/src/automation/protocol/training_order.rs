//! Training's relative saved order, independent from TrackSide above/below.
use serde::{Deserialize, Deserializer, Serialize, de};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TrainingSide {
    Before,
    After,
}

impl<'de> Deserialize<'de> for TrainingSide {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match String::deserialize(deserializer)?.as_str() {
            "before" => Ok(Self::Before),
            "after" => Ok(Self::After),
            other => Err(de::Error::unknown_variant(other, &["before", "after"])),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::automation::protocol::*;
    use serde_json::json;

    fn request(edit: Edit) -> Request {
        Request {
            version: API_VERSION,
            sequence: U64(1),
            document: None,
            command: Command::EditBatch {
                operations: vec![edit],
            },
        }
    }

    #[test]
    fn training_order_wire_requires_positive_distinct_ids_and_separate_placement_strings() {
        for (name, side) in [
            ("before", TrainingSide::Before),
            ("after", TrainingSide::After),
        ] {
            let wire = json!({"edit":"move_training_item","item":"1","anchor":"18446744073709551615","placement":name});
            let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(
                edit,
                Edit::MoveTrainingItem {
                    item: U64(1),
                    anchor: U64(u64::MAX),
                    side
                }
            );
            assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
            assert!(request(edit).validate().is_ok());
            let result = EditResult::MoveTrainingItem {
                item: U64(1),
                anchor: U64(2),
                side,
            };
            let wire =
                json!({"edit":"move_training_item","item":"1","anchor":"2","placement":name});
            assert_eq!(serde_json::to_value(&result).unwrap(), wire);
            assert_eq!(serde_json::from_value::<EditResult>(wire).unwrap(), result);
        }
        for (item, anchor) in [(0, 1), (1, 0), (1, 1)] {
            assert_eq!(
                request(Edit::MoveTrainingItem {
                    item: U64(item),
                    anchor: U64(anchor),
                    side: TrainingSide::Before
                })
                .validate()
                .unwrap_err()
                .code,
                Code::InvalidEdit
            );
        }
        let wire =
            json!({"edit":"move_training_item","item":"1","anchor":"2","placement":"before"});
        for field in ["item", "anchor", "placement"] {
            let mut missing = wire.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<Edit>(missing).is_err());
        }
        for (field, value) in [
            ("item", json!(1)),
            ("anchor", json!("02")),
            ("placement", json!("above")),
            ("placement", json!("Before")),
            ("placement", json!({"before":null})),
            ("placement", json!(null)),
            ("placement", json!(0)),
            ("side", json!("before")),
        ] {
            let mut bad = wire.clone();
            bad[field] = value;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        assert!(
            serde_json::from_value::<Edit>(
                json!({"edit":"move_training_item","item":"1","anchor":"2","side":"before"})
            )
            .is_err()
        );
        for name in ["above", "below"] {
            assert!(serde_json::from_value::<TrackSide>(json!(name)).is_ok());
            assert!(serde_json::from_value::<TrainingSide>(json!(name)).is_err());
        }
        assert!(serde_json::from_value::<TrackSide>(json!("before")).is_err());
        for tag in [
            "move_training_item",
            "move_track",
            "upsert_training_question",
        ] {
            assert!(
                Capabilities::default()
                    .batch_edits
                    .iter()
                    .any(|edit| edit == tag)
            );
        }
    }
}
