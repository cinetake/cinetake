//! Raw saved annotation geometry, not source-video dimensions or effective layout.
use super::ClipPoseValue;
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum AnnotationGeometry {
    None {},
    Stored {
        size: [Option<ClipPoseValue>; 2],
        #[serde(deserialize_with = "required_radius")]
        corner_radius: Option<ClipPoseValue>,
    },
}

fn required_radius<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<ClipPoseValue>, D::Error> {
    Option::<ClipPoseValue>::deserialize(deserializer)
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
    fn annotation_geometry_wire_requires_exact_dimensions_and_preserves_raw_nullable_members() {
        let old = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
        let parsed: ClipInfo = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(parsed.annotation_geometry, None);
        assert_eq!(serde_json::to_value(parsed).unwrap(), old);
        for raw in [
            json!({"state":"none"}),
            json!({"state":"stored","size":[null,"-0"],"corner_radius":"-1"}),
            json!({"state":"stored","size":["99999",null],"corner_radius":null}),
            json!({"state":"stored","size":[null,null],"corner_radius":null}),
        ] {
            assert_eq!(
                serde_json::to_value(
                    serde_json::from_value::<AnnotationGeometry>(raw.clone()).unwrap()
                )
                .unwrap(),
                raw
            );
        }
        for raw in [
            json!({"state":"stored","size":["1","2"]}),
            json!({"state":"stored","corner_radius":null}),
            json!({"state":"stored","size":[null],"corner_radius":null}),
            json!({"state":"stored","size":[null,null,null],"corner_radius":null}),
            json!({"state":"stored","size":[1,2],"corner_radius":null}),
            json!({"state":"stored","size":[null,null],"corner_radius":"NaN"}),
        ] {
            assert!(serde_json::from_value::<AnnotationGeometry>(raw).is_err());
        }
        let size = json!({"edit":"set_annotation_size","clip":"1","width_millipixels":"4000","height_millipixels":"16384000"});
        let radius =
            json!({"edit":"set_annotation_corner_radius","clip":"1","radius_millipixels":"0"});
        for wire in [
            size.clone(),
            radius.clone(),
            json!({"edit":"set_annotation_corner_radius","clip":"1","radius_millipixels":"1000000"}),
        ] {
            let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
            assert!(request(edit).validate().is_ok());
        }
        for (field, value) in [
            ("width_millipixels", "3999"),
            ("height_millipixels", "16384001"),
            ("width_millipixels", "18446744073709551615"),
        ] {
            let mut bad = size.clone();
            bad[field] = json!(value);
            assert_eq!(
                request(serde_json::from_value(bad).unwrap())
                    .validate()
                    .unwrap_err()
                    .code,
                Code::InvalidEdit
            );
        }
        let mut excessive_radius = radius.clone();
        excessive_radius["radius_millipixels"] = json!("1000001");
        assert_eq!(
            request(serde_json::from_value(excessive_radius).unwrap())
                .validate()
                .unwrap_err()
                .code,
            Code::InvalidEdit
        );
        for field in ["clip", "width_millipixels", "height_millipixels"] {
            let mut missing = size.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<Edit>(missing).is_err());
        }
        for (field, value) in [
            ("width_millipixels", json!(4000)),
            ("height_millipixels", json!("016384000")),
            ("width_millipixels", json!("-1")),
            ("radius_millipixels", json!("0")),
        ] {
            let mut bad = size.clone();
            bad[field] = value;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        assert!(
            serde_json::from_value::<Edit>(
                json!({"edit":"set_annotation_corner_radius","clip":"1"})
            )
            .is_err()
        );
        assert!(
            serde_json::from_value::<Edit>(
                json!({"edit":"set_annotation_corner_radius","clip":"1","radius_millipixels":0})
            )
            .is_err()
        );
        for result in [
            EditResult::SetAnnotationSize { clip: U64(1) },
            EditResult::SetAnnotationCornerRadius { clip: U64(1) },
        ] {
            assert_eq!(
                serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap())
                    .unwrap(),
                result
            );
        }
        for tag in [
            "set_annotation_size",
            "set_annotation_corner_radius",
            "set_annotation_stroke",
            "set_clip_corners",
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
