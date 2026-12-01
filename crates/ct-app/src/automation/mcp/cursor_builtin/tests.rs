use super::*;
use crate::automation::protocol::*;
use ct_model::cursor_edit::{BuiltInCursor, CursorReplacement};

#[test]
fn builtin_wire_raw_nullable_hotspot_and_new_closed_schemas_preserve_old_shapes() {
    for (label, shape) in [
        ("arrow", CursorBuiltinShape::Arrow),
        ("ring", CursorBuiltinShape::Ring),
        ("crosshair", CursorBuiltinShape::Crosshair),
    ] {
        let wire = json!({"edit":"set_clip_cursor_builtin","clip":"18446744073709551615","cursor_shape":label});
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(edit).unwrap(), wire);
        assert_eq!(CursorBuiltinShape::from(BuiltInCursor::from(shape)), shape);
    }
    let wire = json!({"edit":"set_clip_cursor_builtin","clip":"1","cursor_shape":"ring"});
    for field in ["clip", "cursor_shape"] {
        let mut bad = wire.clone();
        bad.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Edit>(bad).is_err());
        for value in [
            json!(null),
            json!(1),
            json!("01"),
            json!("+1"),
            json!("-0"),
            json!("1.0"),
        ] {
            let mut bad = wire.clone();
            bad[field] = value;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
    }
    for value in [
        json!("Ring"),
        json!("original"),
        json!("custom"),
        json!({"ring":null}),
        json!(["ring"]),
    ] {
        let mut bad = wire.clone();
        bad["cursor_shape"] = value;
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    for extra in ["shape", "path", "hotspot", "media", "grant"] {
        let mut bad = wire.clone();
        bad[extra] = json!("1");
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    for edit in [
        Edit::SetClipCursorBuiltin {
            clip: U64(0),
            cursor_shape: CursorBuiltinShape::Arrow,
        },
        Edit::ClearClipCursorReplacement { clip: U64(0) },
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
    let old = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"1000"});
    let row: ClipInfo = serde_json::from_value(old.clone()).unwrap();
    assert!(row.cursor_replacement.is_none());
    assert_eq!(serde_json::to_value(row).unwrap(), old);
    let raw = json!({"kind":"custom","hotspot":[null,"-0"]});
    let parsed: ClipCursorReplacement = serde_json::from_value(raw.clone()).unwrap();
    assert_eq!(serde_json::to_value(parsed).unwrap(), raw);
    for value in [
        json!({"kind":"custom"}),
        json!({"kind":"custom","hotspot":[null]}),
        json!({"kind":"custom","hotspot":[null,null,null]}),
        json!({"kind":"custom","hotspot":[0,"0"]}),
        json!({"kind":"custom","hotspot":["NaN","0"]}),
        json!({"kind":"custom","hotspot":["0","0"],"path":"hidden"}),
    ] {
        assert!(serde_json::from_value::<ClipCursorReplacement>(value).is_err());
    }
    for hotspot in [
        [f32::NAN, -0.0],
        [2.5, -3.25],
        [f32::INFINITY, f32::NEG_INFINITY],
    ] {
        let replacement = CursorReplacement::Custom {
            path: "never-expose-or-open-this-path.png".into(),
            hotspot,
        };
        let value =
            serde_json::to_value(ClipCursorReplacement::from_saved(Some(&replacement))).unwrap();
        assert_eq!(value.as_object().unwrap().len(), 2);
        assert!(!value.to_string().contains("never-expose"));
        for (index, number) in hotspot.into_iter().enumerate() {
            assert_eq!(
                value["hotspot"][index],
                serde_json::to_value(ClipPoseValue::from_saved(number)).unwrap()
            );
        }
    }
    for value in [
        json!({"kind":"none"}),
        json!({"kind":"builtin","shape":"crosshair"}),
    ] {
        assert_eq!(
            serde_json::to_value(
                serde_json::from_value::<ClipCursorReplacement>(value.clone()).unwrap()
            )
            .unwrap(),
            value
        );
    }
    let mut schema = json!({"properties":{},"allOf":[]});
    super::super::clip_mask::extend(&mut schema);
    let before = schema.clone();
    extend(&mut schema);
    assert_eq!(schema["properties"], before["properties"]);
    let prior = before["allOf"].as_array().unwrap();
    let branches = schema["allOf"].as_array().unwrap();
    assert_eq!(&branches[..prior.len()], prior.as_slice());
    assert_eq!(branches.len(), prior.len() + 2);
    let set = &branches[prior.len()]["then"];
    assert_eq!(set["required"], json!(["edit", "clip", "cursor_shape"]));
    assert_eq!(set["additionalProperties"], false);
    assert_eq!(
        set["properties"]["cursor_shape"]["enum"],
        json!(["arrow", "ring", "crosshair"])
    );
    assert!(set["properties"].get("shape").is_none());
    assert_eq!(set["properties"]["clip"]["pattern"], "^[1-9][0-9]*$");
    let clear = &branches[prior.len() + 1]["then"];
    assert_eq!(clear["required"], json!(["edit", "clip"]));
    assert_eq!(clear["additionalProperties"], false);
    assert_eq!(clear["properties"].as_object().unwrap().len(), 2);
    for tag in ["set_clip_cursor_builtin", "clear_clip_cursor_replacement"] {
        assert!(
            Capabilities::default()
                .batch_edits
                .contains(&tag.to_owned())
        );
    }
}
