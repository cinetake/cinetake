use super::*;
use crate::automation::protocol::*;
#[test]
fn watermark_style_wire_bounds_required_canonical_fields_and_closed_schema_no_path_authority() {
    let wire = json!({"edit":"set_watermark_style","size_ppm":"20000","opacity_ppm":"1000000","margin_millipixels":"1000000"});
    let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(edit).unwrap(), wire);
    for field in ["size_ppm", "opacity_ppm", "margin_millipixels"] {
        let mut bad = wire.clone();
        bad.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Edit>(bad).is_err());
        for value in [
            json!(0),
            json!(null),
            json!("01"),
            json!("+1"),
            json!("-0"),
            json!("1.0"),
            json!("18446744073709551616"),
        ] {
            let mut bad = wire.clone();
            bad[field] = value;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
    }
    for field in ["path", "anchor", "enabled", "clip"] {
        let mut bad = wire.clone();
        bad[field] = json!("1");
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    for (size, opacity, margin) in [
        (19999, 0, 0),
        (600001, 0, 0),
        (20000, 1000001, 0),
        (20000, 0, 1000001),
    ] {
        assert_eq!(
            Request {
                version: API_VERSION,
                sequence: U64(1),
                document: None,
                command: Command::EditBatch {
                    operations: vec![Edit::SetWatermarkStyle {
                        size_ppm: U64(size),
                        opacity_ppm: U64(opacity),
                        margin_millipixels: U64(margin)
                    }]
                }
            }
            .validate()
            .unwrap_err()
            .code,
            Code::InvalidEdit
        );
    }
    assert_eq!(
        serde_json::to_value(EditResult::SetWatermarkStyle {}).unwrap(),
        json!({"edit":"set_watermark_style"})
    );
    assert!(
        Capabilities::default()
            .batch_edits
            .contains(&"set_watermark_style".to_owned())
    );
    let mut schema = json!({"properties":{"opacity_ppm":{"old":true},"path":{"old":true}},"allOf":[{"old":true}]});
    let before = schema["properties"].clone();
    extend(&mut schema);
    assert_eq!(schema["properties"], before);
    assert_eq!(schema["allOf"][0], json!({"old":true}));
    let rule = &schema["allOf"][1]["then"];
    assert_eq!(
        rule["required"],
        json!(["edit", "size_ppm", "opacity_ppm", "margin_millipixels"])
    );
    assert_eq!(rule["additionalProperties"], false);
    assert!(rule["properties"].get("path").is_none());
}
