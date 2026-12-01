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
fn cursor_magnify_wire_requires_exact_slot_and_raw_missing_is_unavailable() {
    let old = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
    let row: ClipInfo = serde_json::from_value(old.clone()).unwrap();
    assert!(row.cursor_magnify.is_none());
    assert_eq!(serde_json::to_value(row).unwrap(), old);
    for value in [
        json!({"state":"none"}),
        json!({"state":"saved","radius":"-0","zoom":"99"}),
        json!({"state":"saved","radius":null,"zoom":null}),
    ] {
        let raw: ClipCursorMagnify = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(raw).unwrap(), value);
    }
    for value in [
        json!({"state":"saved","radius":null}),
        json!({"state":"saved","zoom":"1"}),
        json!({"state":"saved","radius":"NaN","zoom":"2"}),
        json!({"state":"none","zoom":null}),
    ] {
        assert!(serde_json::from_value::<ClipCursorMagnify>(value).is_err());
    }
    let saved = ct_model::cursor_effects::CursorEffects {
        magnify: Some(ct_model::cursor_effects::CursorMagnify {
            radius: f32::NAN,
            zoom: f32::INFINITY,
        }),
        ..Default::default()
    };
    assert_eq!(
        serde_json::to_value(ClipCursorMagnify::from_saved(&saved)).unwrap(),
        json!({"state":"saved","radius":null,"zoom":null})
    );
    let wire = json!({"edit":"set_clip_cursor_magnify","clip":"1","cursor_radius_millipixels":"20000","zoom_ppm":"1200000"});
    for (radius, zoom) in [("20000", "1200000"), ("400000", "6000000")] {
        let mut value = wire.clone();
        value["cursor_radius_millipixels"] = json!(radius);
        value["zoom_ppm"] = json!(zoom);
        let edit: Edit = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(&edit).unwrap(), value);
        assert!(request(edit).validate().is_ok());
    }
    for (field, value) in [
        ("cursor_radius_millipixels", "19999"),
        ("cursor_radius_millipixels", "400001"),
        ("zoom_ppm", "1199999"),
        ("zoom_ppm", "6000001"),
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
    for field in ["clip", "cursor_radius_millipixels", "zoom_ppm"] {
        let mut missing = wire.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Edit>(missing).is_err());
    }
    for value in [
        json!(20000),
        json!("020000"),
        json!("-1"),
        json!("2e4"),
        json!("18446744073709551616"),
    ] {
        let mut bad = wire.clone();
        bad["cursor_radius_millipixels"] = value;
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    let mut extra = wire;
    extra["path"] = json!("not-authorized");
    assert!(serde_json::from_value::<Edit>(extra).is_err());
    let clear = json!({"edit":"clear_clip_cursor_magnify","clip":"1"});
    let edit: Edit = serde_json::from_value(clear.clone()).unwrap();
    assert_eq!(serde_json::to_value(&edit).unwrap(), clear);
    assert!(request(edit).validate().is_ok());
    assert!(
        serde_json::from_value::<Edit>(
            json!({"edit":"clear_clip_cursor_magnify","clip":"1","zoom_ppm":"2000000"})
        )
        .is_err()
    );
    assert_eq!(
        request(Edit::ClearClipCursorMagnify { clip: U64(0) })
            .validate()
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
}
