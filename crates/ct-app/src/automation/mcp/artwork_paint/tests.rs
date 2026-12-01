use super::*;
use crate::automation::protocol::*;

#[test]
fn artwork_paint_wire_requires_explicit_saved_address_bool_rgba_and_closed_additive_schemas() {
    let wire = json!({"edit":"set_artwork_paint","clip":"18446744073709551615","layer_index":"0","shape_index":"18446744073709551615","stroke":false,"color":[0,1,254,255]});
    let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(edit).unwrap(), wire);
    for field in ["clip", "layer_index", "shape_index", "stroke", "color"] {
        let mut bad = wire.clone();
        bad.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Edit>(bad).is_err());
        for value in [json!(null), json!({}), json!([])] {
            let mut bad = wire.clone();
            bad[field] = value;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
    }
    for field in ["clip", "layer_index", "shape_index"] {
        for value in [
            json!(0),
            json!("01"),
            json!("+1"),
            json!("-0"),
            json!("-1"),
            json!("1.0"),
            json!("18446744073709551616"),
        ] {
            let mut bad = wire.clone();
            bad[field] = value;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
    }
    for value in [json!("false"), json!(0), json!(1)] {
        let mut bad = wire.clone();
        bad["stroke"] = value;
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    for value in [
        json!([0, 1, 2]),
        json!([0, 1, 2, 3, 4]),
        json!([0, 1, 2, 256]),
        json!([0, 1, 2, -1]),
        json!([0, 1, 2, 0.5]),
        json!([0, 1, 2, "0"]),
    ] {
        let mut bad = wire.clone();
        bad["color"] = value;
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    let reset = json!({"edit":"reset_artwork_paint","clip":"1","layer_index":"0","shape_index":"0","stroke":true});
    assert!(serde_json::from_value::<Edit>(reset.clone()).is_ok());
    for extra in [
        "source", "path", "layer", "shape", "index", "opacity", "gradient",
    ] {
        let mut bad = wire.clone();
        bad[extra] = json!("0");
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    let mut bad = reset.clone();
    bad["color"] = json!([0, 0, 0, 0]);
    assert!(serde_json::from_value::<Edit>(bad).is_err());
    for edit in [
        Edit::SetArtworkPaint {
            clip: U64(0),
            layer_index: U64(0),
            shape_index: U64(0),
            stroke: false,
            color: [0; 4],
        },
        Edit::ResetArtworkPaint {
            clip: U64(0),
            layer_index: U64(0),
            shape_index: U64(0),
            stroke: false,
        },
    ] {
        assert_eq!(
            Request {
                version: API_VERSION,
                sequence: U64(1),
                document: None,
                command: Command::EditBatch {
                    operations: vec![edit]
                }
            }
            .validate()
            .unwrap_err()
            .code,
            Code::InvalidEdit
        );
    }
    for result in [
        EditResult::SetArtworkPaint { clip: U64(1) },
        EditResult::ResetArtworkPaint { clip: U64(1) },
    ] {
        let value = serde_json::to_value(&result).unwrap();
        assert_eq!(value.as_object().unwrap().len(), 2);
        assert_eq!(serde_json::from_value::<EditResult>(value).unwrap(), result);
    }
    let mut schema = json!({"properties":{},"allOf":[]});
    super::super::clip_chroma_key::extend(&mut schema);
    super::super::clip_picture_frame::extend(&mut schema);
    let before = schema.clone();
    extend(&mut schema);
    assert_eq!(schema["properties"], before["properties"]);
    let prior = before["allOf"].as_array().unwrap();
    let branches = schema["allOf"].as_array().unwrap();
    assert_eq!(&branches[..prior.len()], prior.as_slice());
    assert_eq!(branches.len(), prior.len() + 2);
    let set = &branches[prior.len()]["then"];
    assert_eq!(
        set["required"],
        json!([
            "edit",
            "clip",
            "layer_index",
            "shape_index",
            "stroke",
            "color"
        ])
    );
    assert_eq!(set["additionalProperties"], false);
    assert_eq!(set["properties"].as_object().unwrap().len(), 6);
    assert_eq!(set["properties"]["color"], super::super::rgba_schema());
    assert_eq!(set["properties"]["clip"]["pattern"], "^[1-9][0-9]*$");
    for field in ["layer_index", "shape_index"] {
        assert_eq!(set["properties"][field], super::super::unsigned_schema());
    }
    let reset = &branches[prior.len() + 1]["then"];
    assert_eq!(
        reset["required"],
        json!(["edit", "clip", "layer_index", "shape_index", "stroke"])
    );
    assert_eq!(reset["additionalProperties"], false);
    assert_eq!(reset["properties"].as_object().unwrap().len(), 5);
    for tag in ["set_artwork_paint", "reset_artwork_paint"] {
        assert!(
            Capabilities::default()
                .batch_edits
                .contains(&tag.to_owned())
        );
    }
}
