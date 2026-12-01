//! Visual click feedback only: independent local bounds, no click sound authority.
use serde_json::{Value, json};
fn radius() -> Value {
    json!({"type":"string","pattern":"^(?:[1-9][0-9]{4}|1[0-4][0-9]{4}|150000)$","maxLength":6})
}
pub(super) fn extend(edit: &mut Value) {
    let properties = edit["properties"].as_object_mut().expect("edit properties");
    // Union for recorded cursor radii, compatible with the independently frozen
    // highlight/spotlight slice. Its broader global rule is never replaced.
    properties.entry("cursor_radius_millipixels").or_insert_with(|| json!({"type":"string","pattern":"^(?:[89][0-9]{3}|[1-9][0-9]{4}|[1-5][0-9]{5}|600000)$","maxLength":6}));
    properties
        .entry("click_style")
        .or_insert_with(|| json!({"type":"string","enum":["rings","target"]}));
    properties
        .entry("left_color")
        .or_insert_with(super::rgba_schema);
    properties
        .entry("right_color")
        .or_insert_with(super::rgba_schema);
    let mut clip = super::unsigned_schema();
    clip["pattern"] = json!("^[1-9][0-9]*$");
    let conditions = edit["allOf"].as_array_mut().expect("edit conditions");
    conditions.push(json!({"if":{"properties":{"edit":{"const":"set_clip_cursor_click_feedback"}},"required":["edit"]},
        "then":{"required":["edit","clip","click_style","left_color","right_color","cursor_radius_millipixels"],
            "properties":{"edit":{"const":"set_clip_cursor_click_feedback"},"clip":clip.clone(),"click_style":{"type":"string","enum":["rings","target"]},"left_color":super::rgba_schema(),"right_color":super::rgba_schema(),"cursor_radius_millipixels":radius()},"additionalProperties":false}}));
    conditions.push(json!({"if":{"properties":{"edit":{"const":"clear_clip_cursor_click_feedback"}},"required":["edit"]},
        "then":{"required":["edit","clip"],"properties":{"edit":{"const":"clear_clip_cursor_click_feedback"},"clip":clip},"additionalProperties":false}}));
}
pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} set_clip_cursor_click_feedback requires positive saved clip, click_style string rings|target, literal left_color/right_color RGBA4, and cursor_radius_millipixels canonical unsigned STRING10000..150000 converted with ordinary f32(integer)/1000 (quantization possible). Only cursor.clicks changes; an existing slot retains its exact finite duration0..10s including -0, while an absent slot uses ClickRings::default duration0.45s. Other saved durations refuse Set unchanged; there is no duration input/clamp/rewrite. This10s bound is only new setter admission, not a model rule or renderer/extreme-clock repair. clear_clip_cursor_click_feedback takes only clip and may remove malformed feedback. Equal Set and absent Clear are true guarded no-ops preserving raw bits/history/async custody, including unrelated legacy NaNs in cursor-only batches. Existing saved primary recorded-cursor, unique target, finite base scale/smoothing, owner/ref/focus/ancestor/track locks/live/pending/atomic rollback/one Undo/retry apply. No sidecar discovery/existence/read/probe or new source grant. Inspect adds optional cursor_click_feedback state none or saved with strict style, literal left/right colors, required nullable radius/duration; finite saved f32 strings preserve -0/out-of-UI/negative legacy duration, each nonfinite scalar is null. Older missing outer field is unavailable. Raw data is not write/readiness/render admission. No click audio, renderer, sound-device, source, settings or output authority is introduced."
    ));
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::protocol::*;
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
    fn click_feedback_strict_wire_raw_nullable_values_and_closed_schema_preserve_other_rules() {
        let wire = json!({"edit":"set_clip_cursor_click_feedback","clip":"1","click_style":"target","left_color":[1,2,3,0],"right_color":[4,5,6,255],"cursor_radius_millipixels":"10000"});
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
        assert!(request(edit).validate().is_ok());
        for field in [
            "clip",
            "click_style",
            "left_color",
            "right_color",
            "cursor_radius_millipixels",
        ] {
            let mut bad = wire.clone();
            bad.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        for (field, value) in [
            ("click_style", json!({"target":null})),
            ("click_style", json!("Target")),
            ("click_style", json!(null)),
            ("left_color", json!([1, 2, 3])),
            ("right_color", json!([1, 2, 3, 256])),
            ("cursor_radius_millipixels", json!(10000)),
            ("cursor_radius_millipixels", json!("010000")),
            ("duration", json!("1")),
        ] {
            let mut bad = wire.clone();
            bad[field] = value;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        for (clip, radius) in [(1, 9999), (1, 150001), (0, 10000)] {
            let mut bad = wire.clone();
            bad["clip"] = json!(clip.to_string());
            bad["cursor_radius_millipixels"] = json!(radius.to_string());
            assert_eq!(
                request(serde_json::from_value(bad).unwrap())
                    .validate()
                    .unwrap_err()
                    .code,
                Code::InvalidEdit
            );
        }
        let clear = json!({"edit":"clear_clip_cursor_click_feedback","clip":"1"});
        assert_eq!(
            serde_json::to_value(serde_json::from_value::<Edit>(clear.clone()).unwrap()).unwrap(),
            clear
        );
        let mut bad = clear;
        bad["click_style"] = json!("rings");
        assert!(serde_json::from_value::<Edit>(bad).is_err());
        let old = json!({"id":"1","track":"2","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
        let row: ClipInfo = serde_json::from_value(old.clone()).unwrap();
        assert!(row.cursor_click_feedback.is_none());
        assert_eq!(serde_json::to_value(row).unwrap(), old);
        let raw = json!({"state":"saved","style":"rings","left_color":[1,2,3,0],"right_color":[4,5,6,255],"radius":null,"duration":"-0"});
        let dto: ClipCursorClickFeedback = serde_json::from_value(raw.clone()).unwrap();
        assert_eq!(serde_json::to_value(dto).unwrap(), raw);
        for field in ["style", "left_color", "right_color", "radius", "duration"] {
            let mut bad = raw.clone();
            bad.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<ClipCursorClickFeedback>(bad).is_err());
        }
        let mut cursor = ct_model::cursor_effects::CursorEffects::default();
        assert_eq!(
            serde_json::to_value(ClipCursorClickFeedback::from_saved(&cursor)).unwrap(),
            json!({"state":"none"})
        );
        cursor.clicks = Some(ct_model::cursor_effects::ClickRings {
            style: ct_model::cursor_effects::ClickStyle::Rings,
            left: [1, 2, 3, 0],
            right: [4, 5, 6, 255],
            radius: f32::NAN,
            duration: -0.0,
        });
        assert_eq!(
            serde_json::to_value(ClipCursorClickFeedback::from_saved(&cursor)).unwrap(),
            raw
        );
        cursor.clicks.as_mut().unwrap().duration = f32::INFINITY;
        assert_eq!(
            serde_json::to_value(ClipCursorClickFeedback::from_saved(&cursor)).unwrap()["duration"],
            Value::Null
        );
        cursor.clicks.as_mut().unwrap().duration = -2.0;
        assert_eq!(
            serde_json::to_value(ClipCursorClickFeedback::from_saved(&cursor)).unwrap()["duration"],
            "-2"
        );
        let mut schema = json!({"properties":{"cursor_radius_millipixels":{"retained_broader":true},"radius_millipixels":{"unrelated":true},"color":{"anyOf":[{"minItems":3},{"minItems":4}]}},"allOf":[{"retained":true}]});
        let old = schema.clone();
        extend(&mut schema);
        for (name, value) in old["properties"].as_object().unwrap() {
            assert_eq!(&schema["properties"][name], value);
        }
        assert_eq!(schema["allOf"][0], old["allOf"][0]);
        assert_eq!(schema["allOf"].as_array().unwrap().len(), 3);
        assert_eq!(
            schema["allOf"][1]["then"]["properties"]["cursor_radius_millipixels"],
            radius()
        );
        for rule in schema["allOf"].as_array().unwrap().iter().skip(1) {
            assert_eq!(rule["then"]["additionalProperties"], false);
        }
        let actual = super::super::tool();
        let schema =
            &actual["inputSchema"]["properties"]["command"]["properties"]["operations"]["items"];
        for tag in [
            "set_clip_cursor_click_feedback",
            "clear_clip_cursor_click_feedback",
        ] {
            assert!(
                schema["properties"]["edit"]["enum"]
                    .as_array()
                    .unwrap()
                    .contains(&json!(tag))
            );
            assert!(
                schema["allOf"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|rule| rule["if"]["properties"]["edit"]["const"] == tag)
            );
        }
    }
}
