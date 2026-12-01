use super::*;
use crate::automation::protocol::*;
use ct_model::matte::MatteMode;

#[test]
fn matte_wire_modes_ids_closed_fields_and_additive_schema_are_exact() {
    for (label, model) in [
        ("alpha", MatteMode::Alpha),
        ("alpha_inverted", MatteMode::AlphaInverted),
        ("luma", MatteMode::Luma),
        ("luma_inverted", MatteMode::LumaInverted),
    ] {
        let wire = json!({"edit":"set_clip_track_matte","clip":"18446744073709551615","matte_track":"9","matte_mode":label});
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(edit).unwrap(), wire);
        let mode = ClipMatteMode::from(model);
        assert_eq!(serde_json::to_value(mode).unwrap(), label);
        assert_eq!(MatteMode::from(mode), model);
    }
    let wire =
        json!({"edit":"set_clip_track_matte","clip":"1","matte_track":"9","matte_mode":"alpha"});
    for field in ["clip", "matte_track", "matte_mode"] {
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
            json!("18446744073709551616"),
        ] {
            let mut bad = wire.clone();
            bad[field] = value;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
    }
    for mode in [
        json!("Alpha"),
        json!("luma-inverted"),
        json!({"alpha":null}),
        json!(["alpha"]),
    ] {
        let mut bad = wire.clone();
        bad["matte_mode"] = mode;
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    for extra in ["track", "mode", "source", "media", "path", "anchor"] {
        let mut bad = wire.clone();
        bad[extra] = json!("9");
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    let clear = json!({"edit":"clear_clip_matte","clip":"1"});
    assert!(serde_json::from_value::<Edit>(clear.clone()).is_ok());
    let mut bad = clear;
    bad["matte_track"] = json!("9");
    assert!(serde_json::from_value::<Edit>(bad).is_err());
    for edit in [
        Edit::SetClipTrackMatte {
            clip: U64(0),
            matte_track: U64(9),
            matte_mode: ClipMatteMode::Alpha,
        },
        Edit::SetClipTrackMatte {
            clip: U64(1),
            matte_track: U64(0),
            matte_mode: ClipMatteMode::Alpha,
        },
        Edit::ClearClipMatte { clip: U64(0) },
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
        EditResult::SetClipTrackMatte { clip: U64(1) },
        EditResult::ClearClipMatte { clip: U64(1) },
    ] {
        let value = serde_json::to_value(&result).unwrap();
        assert_eq!(value.as_object().unwrap().len(), 2);
        assert_eq!(serde_json::from_value::<EditResult>(value).unwrap(), result);
    }
    let mut schema = json!({"properties":{"clip":{"old":true},"track":{"old":true},"mode":{"old":true}},"allOf":[{"old":true}]});
    let before = schema.clone();
    extend(&mut schema);
    assert_eq!(schema["properties"], before["properties"]);
    assert_eq!(schema["allOf"][0], before["allOf"][0]);
    assert_eq!(schema["allOf"].as_array().unwrap().len(), 3);
    let set = &schema["allOf"][1]["then"];
    assert_eq!(
        set["required"],
        json!(["edit", "clip", "matte_track", "matte_mode"])
    );
    assert_eq!(set["additionalProperties"], false);
    assert_eq!(set["properties"].as_object().unwrap().len(), 4);
    for id in ["clip", "matte_track"] {
        assert_eq!(set["properties"][id]["pattern"], "^[1-9][0-9]*$");
        assert_eq!(set["properties"][id]["maxLength"], 20);
    }
    assert_eq!(
        set["properties"]["matte_mode"]["enum"],
        json!(["alpha", "alpha_inverted", "luma", "luma_inverted"])
    );
    let clear = &schema["allOf"][2]["then"];
    assert_eq!(clear["required"], json!(["edit", "clip"]));
    assert_eq!(clear["additionalProperties"], false);
    assert_eq!(clear["properties"].as_object().unwrap().len(), 2);
    for tag in ["set_clip_track_matte", "clear_clip_matte"] {
        assert!(
            Capabilities::default()
                .batch_edits
                .contains(&tag.to_owned())
        );
    }
}
