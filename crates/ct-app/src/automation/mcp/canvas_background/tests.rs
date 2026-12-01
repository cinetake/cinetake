use super::*;
use crate::automation::protocol::*;
#[test]
fn canvas_background_wire_raw_old_omission_and_closed_schema_keep_clip_palette_rules() {
    let wire = json!({"edit":"set_canvas_background","rgba":[0,255,17,0]});
    let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(edit).unwrap(), wire);
    for rgba in [
        json!(null),
        json!([]),
        json!([0, 1, 2]),
        json!([0, 1, 2, 3, 4]),
        json!([0, 0, 0, 256]),
        json!([0, 0, 0, -1]),
        json!([0, 0, 0, 1.0]),
        json!([0, 0, 0, "1"]),
    ] {
        assert!(
            serde_json::from_value::<Edit>(json!({"edit":"set_canvas_background","rgba":rgba}))
                .is_err()
        );
    }
    assert!(serde_json::from_value::<Edit>(json!({"edit":"set_canvas_background"})).is_err());
    assert!(
        serde_json::from_value::<Edit>(
            json!({"edit":"set_canvas_background","rgba":[0,0,0,0],"clip":"1"})
        )
        .is_err()
    );
    assert_eq!(
        serde_json::to_value(EditResult::SetCanvasBackground {}).unwrap(),
        json!({"edit":"set_canvas_background"})
    );
    assert!(
        Capabilities::default()
            .batch_edits
            .contains(&"set_canvas_background".to_owned())
    );
    let old = json!({"document":{"token":"canvas-background-token","instance":"1","epoch":"1","revision":"1","focus":[]},
        "name":"Owned","dirty":false,"canvas":[64,48],"clip_count":"0","marker_count":"0","clips":[],"markers":[],
        "next_clip_offset":null,"next_marker_offset":null,"selected_clips":[],"selection_truncated":false,
        "scope_locked":false,"busy":false,"can_undo":false,"can_redo":false});
    let page: Inspection = serde_json::from_value(old.clone()).unwrap();
    assert!(page.canvas_background.is_none());
    assert_eq!(serde_json::to_value(page).unwrap(), old);
    let mut raw = old.clone();
    raw["canvas_background"] = json!([83, 97, 109, 0]);
    let page: Inspection = serde_json::from_value(raw.clone()).unwrap();
    assert_eq!(page.canvas_background, Some([83, 97, 109, 0]));
    assert_eq!(serde_json::to_value(page).unwrap(), raw);
    let mut schema = json!({"properties":{"rgba":{"old":true},"colors":{"old":true},"clip":{"old":true}},"allOf":[{"old":true}]});
    let before = schema["properties"].clone();
    extend(&mut schema);
    assert_eq!(schema["properties"], before);
    assert_eq!(schema["allOf"][0], json!({"old":true}));
    let rule = &schema["allOf"][1]["then"];
    assert_eq!(rule["required"], json!(["edit", "rgba"]));
    assert_eq!(rule["additionalProperties"], false);
    assert_eq!(rule["properties"]["rgba"]["minItems"], 4);
    assert_eq!(rule["properties"]["rgba"]["maxItems"], 4);
    assert_eq!(rule["properties"]["rgba"]["items"]["maximum"], 255);
}
