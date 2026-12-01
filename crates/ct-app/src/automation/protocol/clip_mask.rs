//! Raw saved mask only, with strict shape strings and no geometry inference.
use super::ClipPoseValue;
use serde::{Deserialize, Deserializer, Serialize, de};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipMaskShape {
    Rectangle,
    Ellipse,
}

impl<'de> Deserialize<'de> for ClipMaskShape {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match String::deserialize(deserializer)?.as_str() {
            "rectangle" => Ok(Self::Rectangle),
            "ellipse" => Ok(Self::Ellipse),
            other => Err(de::Error::unknown_variant(other, &["rectangle", "ellipse"])),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipMask {
    None {},
    Finite {
        shape: ClipMaskShape,
        left: ClipPoseValue,
        top: ClipPoseValue,
        width: ClipPoseValue,
        height: ClipPoseValue,
        radius: ClipPoseValue,
        feather: ClipPoseValue,
        invert: bool,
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
    fn mask_wire_requires_full_typed_geometry_and_preserves_raw_legacy_readback() {
        let old = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
        let parsed: ClipInfo = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(parsed.mask, None);
        assert_eq!(serde_json::to_value(parsed).unwrap(), old);
        let raw = json!({"state":"finite","shape":"ellipse","left":"-0","top":"9","width":"-1","height":"0","radius":"999","feather":"-1","invert":true});
        for value in [
            json!({"state":"none"}),
            raw.clone(),
            json!({"state":"invalid"}),
        ] {
            assert_eq!(
                serde_json::to_value(serde_json::from_value::<ClipMask>(value.clone()).unwrap())
                    .unwrap(),
                value
            );
        }
        for field in [
            "shape", "left", "top", "width", "height", "radius", "feather", "invert",
        ] {
            let mut missing = raw.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<ClipMask>(missing).is_err());
        }
        let wire = json!({"edit":"set_clip_mask","clip":"1","shape":"rectangle","left_ppm":"-1000000","top_ppm":"2000000","width_ppm":"10000","height_ppm":"3000000","radius_millipixels":"400000","feather_millipixels":"200000","invert":false});
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
        assert!(request(edit).validate().is_ok());
        for field in wire
            .as_object()
            .unwrap()
            .keys()
            .filter(|field| field.as_str() != "edit")
        {
            let mut missing = wire.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<Edit>(missing).is_err());
        }
        for (field, value) in [
            ("left_ppm", "-1000001"),
            ("top_ppm", "2000001"),
            ("left_ppm", "-9223372036854775808"),
            ("width_ppm", "9999"),
            ("height_ppm", "3000001"),
            ("radius_millipixels", "400001"),
            ("feather_millipixels", "200001"),
            ("width_ppm", "18446744073709551615"),
        ] {
            let mut bad = wire.clone();
            bad[field] = json!(value);
            assert_eq!(
                request(serde_json::from_value(bad).unwrap())
                    .validate()
                    .unwrap_err()
                    .code,
                Code::InvalidEdit
            );
        }
        for value in [
            json!("Rectangle"),
            json!(" ellipse"),
            json!({"rectangle":null}),
            json!(null),
            json!(0),
        ] {
            assert!(serde_json::from_value::<ClipMaskShape>(value).is_err());
        }
        assert_eq!(
            serde_json::from_value::<ClipMaskShape>(json!("ellipse")).unwrap(),
            ClipMaskShape::Ellipse
        );
        for (field, value) in [
            ("left_ppm", json!("-0")),
            ("top_ppm", json!(0)),
            ("width_ppm", json!("010000")),
            ("invert", json!("false")),
            ("invert", json!(0)),
        ] {
            let mut bad = wire.clone();
            bad[field] = value;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        let clear: Edit =
            serde_json::from_value(json!({"edit":"clear_clip_mask","clip":"1"})).unwrap();
        assert!(request(clear).validate().is_ok());
        assert!(
            serde_json::from_value::<Edit>(
                json!({"edit":"clear_clip_mask","clip":"1","invert":false})
            )
            .is_err()
        );
        for result in [
            EditResult::SetClipMask { clip: U64(1) },
            EditResult::ClearClipMask { clip: U64(1) },
        ] {
            assert_eq!(
                serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap())
                    .unwrap(),
                result
            );
        }
        for tag in [
            "set_clip_mask",
            "clear_clip_mask",
            "set_clip_crop",
            "set_clip_glow",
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
