//! Raw saved noise-removal metadata, independent from DSP or edit permission.
use super::ClipPoseValue;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipNoiseRemoval {
    None {},
    Finite { amount: ClipPoseValue },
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
    fn noise_removal_wire_keeps_old_omission_zero_presence_and_strict_amount_bounds() {
        let old = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
        let missing: ClipInfo = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(missing.audio_noise_removal, None);
        assert_eq!(serde_json::to_value(missing).unwrap(), old);
        for wire in [
            json!({"state":"none"}),
            json!({"state":"finite","amount":"0"}),
            json!({"state":"finite","amount":"-0"}),
            json!({"state":"finite","amount":"2"}),
            json!({"state":"invalid"}),
        ] {
            let value: ClipNoiseRemoval = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(serde_json::to_value(value).unwrap(), wire);
        }
        for invalid in [
            json!({"state":"none","amount":"0"}),
            json!({"state":"finite"}),
            json!({"state":"finite","amount":0}),
            json!({"state":"finite","amount":"0.0"}),
            json!({"state":"finite","amount":"NaN"}),
            json!({"state":"invalid","amount":"0"}),
        ] {
            assert!(serde_json::from_value::<ClipNoiseRemoval>(invalid).is_err());
        }
        for amount in [0_u64, 1, 1_000_000] {
            let wire = json!({"edit":"set_clip_noise_removal","clip":"18446744073709551615","amount_ppm":amount.to_string()});
            let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
            assert!(request(edit).validate().is_ok());
        }
        for amount in [1_000_001, u64::MAX] {
            assert_eq!(
                request(Edit::SetClipNoiseRemoval {
                    clip: U64(1),
                    amount_ppm: U64(amount)
                })
                .validate()
                .unwrap_err()
                .code,
                Code::InvalidEdit
            );
        }
        for invalid in [
            json!({"edit":"set_clip_noise_removal","clip":"1"}),
            json!({"edit":"set_clip_noise_removal","clip":"1","amount_ppm":0}),
            json!({"edit":"set_clip_noise_removal","clip":"1","amount_ppm":"00"}),
            json!({"edit":"set_clip_noise_removal","clip":"1","amount_ppm":"-1"}),
            json!({"edit":"clear_clip_noise_removal","clip":"1","amount_ppm":"0"}),
            json!({"edit":"clear_clip_noise_removal"}),
        ] {
            assert!(serde_json::from_value::<Edit>(invalid).is_err());
        }
        let clear: Edit =
            serde_json::from_value(json!({"edit":"clear_clip_noise_removal","clip":"1"})).unwrap();
        assert!(request(clear).validate().is_ok());
        for result in [
            EditResult::SetClipNoiseRemoval { clip: U64(1) },
            EditResult::ClearClipNoiseRemoval { clip: U64(1) },
        ] {
            assert_eq!(
                serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap())
                    .unwrap(),
                result
            );
        }
        for tag in ["set_clip_noise_removal", "clear_clip_noise_removal"] {
            assert!(
                Capabilities::default()
                    .batch_edits
                    .iter()
                    .any(|edit| edit == tag)
            );
        }
    }
}
