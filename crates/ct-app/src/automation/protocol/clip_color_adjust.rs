//! Saved built-in ColorAdjust values, not custom shader parameters or admission.
use super::ClipPoseValue;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipColorAdjust {
    None {},
    Finite {
        brightness: ClipPoseValue,
        contrast: ClipPoseValue,
        saturation: ClipPoseValue,
        temperature: ClipPoseValue,
        gamma: ClipPoseValue,
    },
    Invalid {},
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn color_adjust_wire_requires_all_five_bounded_values_and_preserves_raw_old_replies() {
        let old = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
        let legacy: ClipInfo = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(legacy.color_adjust, None);
        assert_eq!(serde_json::to_value(legacy).unwrap(), old);
        let raw = json!({"state":"finite","brightness":"-0","contrast":"2","saturation":"-2","temperature":"3","gamma":"0"});
        for value in [
            json!({"state":"none"}),
            raw.clone(),
            json!({"state":"invalid"}),
        ] {
            let parsed: ClipColorAdjust = serde_json::from_value(value.clone()).unwrap();
            assert_eq!(serde_json::to_value(parsed).unwrap(), value);
        }
        for field in [
            "brightness",
            "contrast",
            "saturation",
            "temperature",
            "gamma",
        ] {
            let mut missing = raw.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<ClipColorAdjust>(missing).is_err());
            let mut nonfinite = raw.clone();
            nonfinite[field] = json!("NaN");
            assert!(serde_json::from_value::<ClipColorAdjust>(nonfinite).is_err());
        }
        for bad in [
            json!({"state":"none","brightness":"0"}),
            json!({"state":"invalid","gamma":"1"}),
        ] {
            assert!(serde_json::from_value::<ClipColorAdjust>(bad).is_err());
        }
        let wire = json!({"edit":"set_clip_color_adjust","clip":"18446744073709551615","brightness_milli":"-1000","contrast_milli":"1000","saturation_milli":"0","temperature_milli":"-1","gamma_milli":"200"});
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
        assert!(request(edit).validate().is_ok());
        let mut upper = wire.clone();
        upper["gamma_milli"] = json!("3000");
        assert!(
            request(serde_json::from_value(upper).unwrap())
                .validate()
                .is_ok()
        );
        for field in [
            "clip",
            "brightness_milli",
            "contrast_milli",
            "saturation_milli",
            "temperature_milli",
            "gamma_milli",
        ] {
            let mut missing = wire.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<Edit>(missing).is_err());
            let mut number = wire.clone();
            number[field] = json!(0);
            assert!(serde_json::from_value::<Edit>(number).is_err());
        }
        for (field, value) in [
            ("brightness_milli", "-1001"),
            ("contrast_milli", "1001"),
            ("saturation_milli", "-9223372036854775808"),
            ("temperature_milli", "9223372036854775807"),
            ("gamma_milli", "199"),
            ("gamma_milli", "3001"),
            ("gamma_milli", "18446744073709551615"),
        ] {
            let mut bad = wire.clone();
            bad[field] = json!(value);
            assert_eq!(
                request(serde_json::from_value(bad).unwrap())
                    .validate()
                    .unwrap_err()
                    .code,
                Code::InvalidEdit,
                "{field}={value}"
            );
        }
        for (field, value) in [
            ("brightness_milli", "-0"),
            ("contrast_milli", "01"),
            ("gamma_milli", "1.0"),
        ] {
            let mut bad = wire.clone();
            bad[field] = json!(value);
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        let mut extra = wire.clone();
        extra["enabled"] = json!(true);
        assert!(serde_json::from_value::<Edit>(extra).is_err());
        let clear: Edit =
            serde_json::from_value(json!({"edit":"clear_clip_color_adjust","clip":"1"})).unwrap();
        assert!(request(clear).validate().is_ok());
        assert!(
            serde_json::from_value::<Edit>(
                json!({"edit":"clear_clip_color_adjust","clip":"1","gamma_milli":"1000"})
            )
            .is_err()
        );
        for result in [
            EditResult::SetClipColorAdjust { clip: U64(1) },
            EditResult::ClearClipColorAdjust { clip: U64(1) },
        ] {
            assert_eq!(
                serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap())
                    .unwrap(),
                result
            );
        }
        for tag in [
            "set_clip_color_adjust",
            "clear_clip_color_adjust",
            "set_clip_color_enabled",
            "set_clip_color_parameter",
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
