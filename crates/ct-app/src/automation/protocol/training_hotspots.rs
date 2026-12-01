//! Exact integer input for saved root hotspots; export-duration admission is separate.
use super::{I64, MAX_TRAINING_HOTSPOT_PPM, MAX_TRAINING_HOTSPOT_TEXT_BYTES, U64};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrainingHotspotInput {
    pub id: U64,
    pub label: String,
    pub start: I64,
    pub end: I64,
    pub target: I64,
    pub rect_ppm: [U64; 4],
}

pub(in crate::automation) fn valid_training_hotspot_input(hotspot: &TrainingHotspotInput) -> bool {
    let [x, y, width, height] = hotspot.rect_ppm.map(|value| value.0);
    hotspot.id.0 != 0
        && hotspot.label.len() <= MAX_TRAINING_HOTSPOT_TEXT_BYTES
        && !hotspot.label.contains('\0')
        && !hotspot.label.trim().is_empty()
        && hotspot.start.0 >= 0
        && hotspot.end.0 > hotspot.start.0
        && hotspot.target.0 >= 0
        && x < MAX_TRAINING_HOTSPOT_PPM
        && y < MAX_TRAINING_HOTSPOT_PPM
        && (1..=MAX_TRAINING_HOTSPOT_PPM).contains(&width)
        && (1..=MAX_TRAINING_HOTSPOT_PPM).contains(&height)
        && x.checked_add(width)
            .is_some_and(|end| end <= MAX_TRAINING_HOTSPOT_PPM)
        && y.checked_add(height)
            .is_some_and(|end| end <= MAX_TRAINING_HOTSPOT_PPM)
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
    fn training_hotspot_wire_requires_complete_integer_ppm_and_checked_storage_bounds() {
        assert_eq!(MAX_TRAINING_HOTSPOT_TEXT_BYTES, 8192);
        assert_eq!(MAX_TRAINING_TEXT_BYTES, 512);
        let hotspot = json!({"id":"1","label":" Literal <hotspot> Ä ","start":"0","end":"1","target":"9223372036854775807","rect_ppm":["100000","200000","300000","400000"]});
        let input: TrainingHotspotInput = serde_json::from_value(hotspot.clone()).unwrap();
        assert!(valid_training_hotspot_input(&input));
        assert_eq!(serde_json::to_value(&input).unwrap(), hotspot);
        let wire = json!({"edit":"upsert_training_hotspot","hotspot":hotspot});
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
        assert!(request(edit).validate().is_ok());
        for rect in [
            json!(["0", "0", "1000000", "1000000"]),
            json!(["999999", "999999", "1", "1"]),
        ] {
            let mut good = hotspot.clone();
            good["rect_ppm"] = rect;
            good["label"] = json!("é".repeat(4096));
            assert!(valid_training_hotspot_input(
                &serde_json::from_value(good).unwrap()
            ));
        }
        for (field, value) in [
            ("id", json!("0")),
            ("label", json!(" \n\t")),
            ("label", json!("é".repeat(4096) + "x")),
            ("label", json!("a\0b")),
            ("start", json!("-1")),
            ("end", json!("0")),
            ("target", json!("-1")),
            ("rect_ppm", json!(["1000000", "0", "1", "1"])),
            ("rect_ppm", json!(["0", "0", "0", "1"])),
            ("rect_ppm", json!(["0", "0", "1", "1000001"])),
            ("rect_ppm", json!(["700001", "0", "300000", "1"])),
            ("rect_ppm", json!(["0", "0", "18446744073709551615", "1"])),
        ] {
            let mut bad = hotspot.clone();
            bad[field] = value;
            assert_eq!(
                request(
                    serde_json::from_value(json!({"edit":"upsert_training_hotspot","hotspot":bad}))
                        .unwrap()
                )
                .validate()
                .unwrap_err()
                .code,
                Code::InvalidEdit
            );
        }
        for field in hotspot.as_object().unwrap().keys() {
            let mut missing = hotspot.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<TrainingHotspotInput>(missing).is_err());
        }
        for (field, value) in [
            ("id", json!(1)),
            ("start", json!(0)),
            ("end", json!("01")),
            ("rect_ppm", json!(["0", "0", "1"])),
            ("rect_ppm", json!(["0", "0", "1", "1", "1"])),
            ("rect_ppm", json!([0, "0", "1", "1"])),
            ("rect_ppm", json!(["0", "0", "01", "1"])),
            ("url", json!("unused")),
        ] {
            let mut bad = hotspot.clone();
            bad[field] = value;
            assert!(serde_json::from_value::<TrainingHotspotInput>(bad).is_err());
        }
        assert!(
            serde_json::from_value::<Edit>(json!({"edit":"upsert_training_hotspot","hotspot":"1"}))
                .is_err()
        );
        assert!(
            serde_json::from_value::<Edit>(
                json!({"edit":"remove_training_hotspot","hotspot":hotspot})
            )
            .is_err()
        );
        assert_eq!(
            request(Edit::RemoveTrainingHotspot { hotspot: U64(0) })
                .validate()
                .unwrap_err()
                .code,
            Code::InvalidEdit
        );
        assert!(
            request(Edit::RemoveTrainingHotspot { hotspot: U64(1) })
                .validate()
                .is_ok()
        );
        for result in [
            EditResult::UpsertTrainingHotspot { hotspot: U64(1) },
            EditResult::RemoveTrainingHotspot { hotspot: U64(1) },
        ] {
            assert_eq!(
                serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap())
                    .unwrap(),
                result
            );
        }
        for tag in [
            "upsert_training_hotspot",
            "remove_training_hotspot",
            "set_training_pass_percent",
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
