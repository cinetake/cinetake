//! Explicit setter units and raw region metadata; these do not change effect kind.
use super::{ClipPoseValue, U64};
use serde::{Deserialize, Deserializer, Serialize, de};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "unit", rename_all = "lowercase", deny_unknown_fields)]
pub enum AnnotationRegionAmount {
    Pixels { millipixels: U64 },
    Ratio { ppm: U64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AnnotationRegionKind {
    Blur,
    Pixelate,
    Highlight,
    Spotlight,
}

impl<'de> Deserialize<'de> for AnnotationRegionKind {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match String::deserialize(deserializer)?.as_str() {
            "blur" => Ok(Self::Blur),
            "pixelate" => Ok(Self::Pixelate),
            "highlight" => Ok(Self::Highlight),
            "spotlight" => Ok(Self::Spotlight),
            other => Err(de::Error::unknown_variant(
                other,
                &["blur", "pixelate", "highlight", "spotlight"],
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum AnnotationRegion {
    None {},
    Stored {
        kind: AnnotationRegionKind,
        #[serde(deserialize_with = "required_nullable")]
        amount: Option<ClipPoseValue>,
        #[serde(deserialize_with = "required_nullable")]
        feather: Option<ClipPoseValue>,
        ellipse: bool,
    },
}

fn required_nullable<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    Option::<T>::deserialize(deserializer)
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
    fn annotation_region_wire_requires_explicit_units_and_raw_nullable_amount_feather() {
        let old = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
        let parsed: ClipInfo = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(parsed.annotation_region, None);
        assert_eq!(serde_json::to_value(parsed).unwrap(), old);
        let raw =
            json!({"state":"stored","kind":"blur","amount":null,"feather":"-0","ellipse":true});
        for value in [
            json!({"state":"none"}),
            raw.clone(),
            json!({"state":"stored","kind":"spotlight","amount":"-1","feather":null,"ellipse":false}),
        ] {
            assert_eq!(
                serde_json::to_value(
                    serde_json::from_value::<AnnotationRegion>(value.clone()).unwrap()
                )
                .unwrap(),
                value
            );
        }
        for field in ["kind", "amount", "feather", "ellipse"] {
            let mut missing = raw.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<AnnotationRegion>(missing).is_err());
        }
        for bad in [json!({"blur":null}), json!("Blur"), json!(null)] {
            assert!(serde_json::from_value::<AnnotationRegionKind>(bad).is_err());
        }
        let wire = json!({"edit":"set_annotation_region","clip":"1","amount":{"unit":"pixels","millipixels":"1000"},"feather_millipixels":"200000","ellipse":false});
        for amount in [
            json!({"unit":"pixels","millipixels":"1000"}),
            json!({"unit":"pixels","millipixels":"200000"}),
            json!({"unit":"ratio","ppm":"0"}),
            json!({"unit":"ratio","ppm":"1000000"}),
        ] {
            let mut good = wire.clone();
            good["amount"] = amount;
            let edit: Edit = serde_json::from_value(good.clone()).unwrap();
            assert_eq!(serde_json::to_value(&edit).unwrap(), good);
            assert!(request(edit).validate().is_ok());
        }
        for amount in [
            json!({"unit":"pixels","millipixels":"999"}),
            json!({"unit":"pixels","millipixels":"200001"}),
            json!({"unit":"ratio","ppm":"1000001"}),
            json!({"unit":"pixels","millipixels":"18446744073709551615"}),
        ] {
            let mut bad = wire.clone();
            bad["amount"] = amount;
            assert_eq!(
                request(serde_json::from_value(bad).unwrap())
                    .validate()
                    .unwrap_err()
                    .code,
                Code::InvalidEdit
            );
        }
        let mut feather = wire.clone();
        feather["feather_millipixels"] = json!("200001");
        assert_eq!(
            request(serde_json::from_value(feather).unwrap())
                .validate()
                .unwrap_err()
                .code,
            Code::InvalidEdit
        );
        for field in ["clip", "amount", "feather_millipixels", "ellipse"] {
            let mut missing = wire.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<Edit>(missing).is_err());
        }
        for amount in [
            json!({"unit":"pixels"}),
            json!({"unit":"ratio"}),
            json!({"unit":"pixels","millipixels":1000}),
            json!({"unit":"pixels","millipixels":"01000"}),
            json!({"unit":"ratio","ppm":"1","millipixels":"1000"}),
            json!({"unit":"blur","millipixels":"1000"}),
            json!(0.5),
        ] {
            let mut bad = wire.clone();
            bad["amount"] = amount;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        let mut kind = wire.clone();
        kind["kind"] = json!("highlight");
        assert!(serde_json::from_value::<Edit>(kind).is_err());
        let mut ellipse = wire.clone();
        ellipse["ellipse"] = json!("false");
        assert!(serde_json::from_value::<Edit>(ellipse).is_err());
        let result = EditResult::SetAnnotationRegion { clip: U64(1) };
        assert_eq!(
            serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap()).unwrap(),
            result
        );
        for tag in [
            "set_annotation_region",
            "set_annotation_size",
            "set_clip_mask",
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
