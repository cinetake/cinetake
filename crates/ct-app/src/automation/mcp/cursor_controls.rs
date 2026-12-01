//! Narrow existing cursor scalars; old picture scale and track hidden rules stay exact.
use serde_json::{Value, json};
fn scale() -> Value {
    json!({"type":"string","pattern":"^(?:2[5-9][0-9]{4}|[3-9][0-9]{5}|[1-3][0-9]{6}|4000000)$","maxLength":7})
}
fn smoothing() -> Value {
    json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,5}|1000000)$","maxLength":7})
}
pub(super) fn extend(edit: &mut Value) {
    let properties = edit["properties"].as_object_mut().expect("edit properties");
    properties.entry("smoothing_ppm").or_insert_with(smoothing);
    properties
        .entry("hidden")
        .or_insert(json!({"type":"boolean"}));
    // scale_ppm is already broader for picture scale; never overwrite that rule.
    properties.entry("scale_ppm").or_insert_with(scale);
    let mut clip = super::unsigned_schema();
    clip["pattern"] = json!("^[1-9][0-9]*$");
    let conditions = edit["allOf"].as_array_mut().expect("edit conditions");
    for (tag, field, value) in [
        (
            "set_clip_cursor_hidden",
            "hidden",
            json!({"type":"boolean"}),
        ),
        ("set_clip_cursor_scale", "scale_ppm", scale()),
        ("set_clip_cursor_smoothing", "smoothing_ppm", smoothing()),
    ] {
        let mut properties = serde_json::Map::new();
        properties.insert("edit".into(), json!({"const":tag}));
        properties.insert("clip".into(), clip.clone());
        properties.insert(field.into(), value);
        conditions.push(json!({"if":{"properties":{"edit":{"const":tag}},"required":["edit"]},
            "then":{"required":["edit","clip",field],"properties":properties,"additionalProperties":false}}));
    }
}
pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} set_clip_cursor_hidden requires positive saved clip and strict boolean hidden; set_clip_cursor_scale requires scale_ppm250000..4000000; set_clip_cursor_smoothing requires smoothing_ppm0..1000000, canonical unsigned decimal STRING PPM with ordinary f32(integer)/1000000 conversion. Only the named saved scalar changes. Target must resolve uniquely/unlocked in current focus to bound Media video with one saved media item and its already-declared screen/primary recorded cursor according to Project::cursor_path. No sidecar discovery/path read/existence/probe/data parsing or new source permission occurs. Both old scalar values must be finite; finite out-of-UI values remain raw and a named setter may replace only its field. Equal requests retain raw bits/history/async ownership after all owner/ref/scope/fixed-point/locks/Busy/live/pending/human-draft guards; atomic batch/one Undo/retry stay shared. Inspect adds optional cursor_controls{{hidden,scale,smoothing}}: new rows always present; required nullable canonical finite-f32 scalar strings report nonfinite as explicit null, old missing summary unavailable. Raw controls do not imply actual cursor data/readiness/edit permission; no path exposure, renderer/device/source/output or settings grant is added."
    ));
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::protocol::*;
    #[test]
    fn cursor_controls_wire_raw_null_and_closed_schema_preserve_older_reply_semantics() {
        let old = json!({"id":"1","track":"2","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
        let row: ClipInfo = serde_json::from_value(old.clone()).unwrap();
        assert!(row.cursor_controls.is_none());
        assert_eq!(serde_json::to_value(row).unwrap(), old);
        let raw = json!({"hidden":true,"scale":null,"smoothing":"-0"});
        let summary: ClipCursorControls = serde_json::from_value(raw.clone()).unwrap();
        assert!(summary.scale.is_none());
        assert_eq!(serde_json::to_value(summary).unwrap(), raw);
        for field in ["hidden", "scale", "smoothing"] {
            let mut missing = raw.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<ClipCursorControls>(missing).is_err());
        }
        assert!(
            serde_json::from_value::<Edit>(
                json!({"edit":"set_clip_cursor_hidden","clip":"1","hidden":"true"})
            )
            .is_err()
        );
        assert!(serde_json::from_value::<Edit>(json!({"edit":"set_clip_cursor_scale","clip":"1","scale_ppm":"1000000","cursor_path":"not-authorized"})).is_err());
        for edit in [
            Edit::SetClipCursorScale {
                clip: U64(1),
                scale_ppm: U64(249999),
            },
            Edit::SetClipCursorSmoothing {
                clip: U64(1),
                smoothing_ppm: U64(1000001),
            },
        ] {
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
        let mut schema = json!({"properties":{"scale_ppm":{"old-picture-range":true},"hidden":{"type":"boolean"}},"allOf":[{"old":true}]});
        extend(&mut schema);
        assert_eq!(
            schema["properties"]["scale_ppm"],
            json!({"old-picture-range":true})
        );
        assert_eq!(schema["allOf"][0], json!({"old":true}));
        assert_eq!(schema["allOf"].as_array().unwrap().len(), 4);
        assert_eq!(
            schema["allOf"][2]["then"]["properties"]["scale_ppm"],
            scale()
        );
        assert_eq!(schema["allOf"][2]["then"]["additionalProperties"], false);
        assert!(
            Capabilities::default()
                .batch_edits
                .contains(&"set_clip_cursor_hidden".to_owned())
        );
    }
}
