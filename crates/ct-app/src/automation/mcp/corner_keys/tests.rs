use super::*;
use crate::automation::protocol::*;

#[test]
fn corner_key_wire_requires_canonical_fields_bounds_five_easings_and_closed_additive_schema() {
    let upsert = json!({"edit":"upsert_clip_corner_key","clip":"18446744073709551615","corner_index":"3","time":"0","x_ppm":"-2000000","y_ppm":"3000000"});
    let operation: Edit = serde_json::from_value(upsert.clone()).unwrap();
    assert_eq!(serde_json::to_value(operation).unwrap(), upsert);
    for tag in [
        "upsert_clip_corner_key",
        "remove_clip_corner_key",
        "set_clip_corner_key_easing",
    ] {
        let mut wire =
            json!({"edit":tag,"clip":"1","corner_index":"0","time":"9223372036854775807"});
        if tag == "upsert_clip_corner_key" {
            wire["x_ppm"] = json!("0");
            wire["y_ppm"] = json!("0");
        }
        if tag == "set_clip_corner_key_easing" {
            wire["easing"] = json!("hold");
        }
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(edit).unwrap(), wire);
        let fields = wire
            .as_object()
            .unwrap()
            .keys()
            .filter(|field| field.as_str() != "edit")
            .cloned()
            .collect::<Vec<_>>();
        for field in fields {
            let mut missing = wire.clone();
            missing.as_object_mut().unwrap().remove(&field);
            assert!(serde_json::from_value::<Edit>(missing).is_err());
            for value in [
                json!(null),
                json!(0),
                json!("01"),
                json!("+1"),
                json!("-0"),
                json!("1.0"),
            ] {
                let mut bad = wire.clone();
                bad[&field] = value;
                assert!(
                    serde_json::from_value::<Edit>(bad).is_err(),
                    "{tag}/{field}"
                );
            }
        }
        let mut extra = wire.clone();
        extra["corners"] = json!([]);
        assert!(serde_json::from_value::<Edit>(extra).is_err());
    }
    for tag in ["linear", "ease_in", "ease_out", "ease_in_out", "hold"] {
        let wire = json!({"edit":"set_clip_corner_key_easing","clip":"1","corner_index":"2","time":"0","easing":tag});
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(edit).unwrap(), wire);
    }
    for easing in [json!("Linear"), json!({"linear":null}), json!(null)] {
        assert!(serde_json::from_value::<Edit>(json!({"edit":"set_clip_corner_key_easing","clip":"1","corner_index":"0","time":"0","easing":easing})).is_err());
    }
    for (field, value) in [
        ("clip", "0"),
        ("corner_index", "4"),
        ("corner_index", "18446744073709551615"),
        ("time", "-1"),
        ("x_ppm", "-2000001"),
        ("y_ppm", "3000001"),
    ] {
        let mut wire = upsert.clone();
        wire[field] = json!(value);
        let edit: Edit = serde_json::from_value(wire).unwrap();
        assert!(
            Request {
                version: API_VERSION,
                sequence: U64(1),
                document: None,
                command: Command::EditBatch {
                    operations: vec![edit]
                }
            }
            .validate()
            .is_err()
        );
    }
    let mut schema = json!({"properties":{"corners":{"old":true},"x_ppm":{"old":true},"y_ppm":{"old":true},"time":{"old":true},"easing":{"old":true},"radius_millipixels":{"old":true}},"allOf":[{"old":true}]});
    let before = schema.clone();
    extend(&mut schema);
    assert_eq!(schema["properties"], before["properties"]);
    assert_eq!(schema["allOf"][0], before["allOf"][0]);
    let required = [
        json!(["edit", "clip", "corner_index", "time", "x_ppm", "y_ppm"]),
        json!(["edit", "clip", "corner_index", "time"]),
        json!(["edit", "clip", "corner_index", "time", "easing"]),
    ];
    for (index, tag) in [
        "upsert_clip_corner_key",
        "remove_clip_corner_key",
        "set_clip_corner_key_easing",
    ]
    .into_iter()
    .enumerate()
    {
        let branch = &schema["allOf"][index + 1]["then"];
        assert_eq!(branch["required"], required[index]);
        assert_eq!(branch["additionalProperties"], false);
        assert_eq!(branch["properties"]["corner_index"]["pattern"], "^[0-3]$");
        assert!(
            Capabilities::default()
                .batch_edits
                .contains(&tag.to_owned())
        );
    }
    for result in [
        EditResult::UpsertClipCornerKey {
            clip: U64(u64::MAX),
        },
        EditResult::RemoveClipCornerKey { clip: U64(1) },
        EditResult::SetClipCornerKeyEasing { clip: U64(2) },
    ] {
        assert_eq!(
            serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap()).unwrap(),
            result
        );
    }
}
