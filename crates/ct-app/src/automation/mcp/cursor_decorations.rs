//! Cursor-specific radius arguments leave all unrelated radius schemas untouched.
use serde_json::{Value, json};
fn radius(min: u64, max: u64) -> Value {
    let pattern = match (min, max) {
        (8000, 200000) => "^(?:[89][0-9]{3}|[1-9][0-9]{4}|1[0-9]{5}|200000)$",
        (20000, 600000) => "^(?:[2-9][0-9]{4}|[1-5][0-9]{5}|600000)$",
        (8000, 600000) => "^(?:[89][0-9]{3}|[1-9][0-9]{4}|[1-5][0-9]{5}|600000)$",
        _ => unreachable!("only the three cursor radius ranges are registered"),
    };
    json!({"type":"string","pattern":pattern,"maxLength":6,"description":format!("Required canonical integer millipixel STRING {min}..{max}; typed service checks numeric bounds before ordinary f32/1000 conversion.")})
}
fn dim() -> Value {
    json!({"type":"string","pattern":"^(0|[1-9][0-9]{0,5}|1000000)$","maxLength":7})
}
pub(super) fn extend(edit: &mut Value) {
    let properties = edit["properties"].as_object_mut().expect("edit properties");
    properties
        .entry("cursor_radius_millipixels")
        .or_insert_with(|| radius(8000, 600000));
    properties.entry("dim_ppm").or_insert_with(dim);
    let mut clip = super::unsigned_schema();
    clip["pattern"] = json!("^[1-9][0-9]*$");
    let conditions = edit["allOf"].as_array_mut().expect("edit conditions");
    conditions.push(json!({"if":{"properties":{"edit":{"const":"set_clip_cursor_highlight"}},"required":["edit"]},"then":{"required":["edit","clip","color","cursor_radius_millipixels"],"properties":{"edit":{"const":"set_clip_cursor_highlight"},"clip":clip.clone(),"color":super::rgba_schema(),"cursor_radius_millipixels":radius(8000,200000)},"additionalProperties":false}}));
    conditions.push(json!({"if":{"properties":{"edit":{"const":"set_clip_cursor_spotlight"}},"required":["edit"]},"then":{"required":["edit","clip","cursor_radius_millipixels","dim_ppm"],"properties":{"edit":{"const":"set_clip_cursor_spotlight"},"clip":clip.clone(),"cursor_radius_millipixels":radius(20000,600000),"dim_ppm":dim()},"additionalProperties":false}}));
    for tag in ["clear_clip_cursor_highlight", "clear_clip_cursor_spotlight"] {
        conditions.push(json!({"if":{"properties":{"edit":{"const":tag}},"required":["edit"]},"then":{"required":["edit","clip"],"properties":{"edit":{"const":tag},"clip":clip.clone()},"additionalProperties":false}}));
    }
}
pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} set_clip_cursor_highlight requires clip, literal RGBA4 color and cursor_radius_millipixels8000..200000; set_clip_cursor_spotlight requires clip,cursor_radius_millipixels20000..600000,dim_ppm0..1000000. Canonical unsigned STRING inputs convert with ordinary f32(integer)/1000 recorded pixels or /1000000 dim (quantization possible), never clamp/default. Clear named highlight/spotlight takes only clip; absence and same requested values are true guarded no-ops, preserving numeric-zero signs and unrelated legacy NaN bits/history/async custody in cursor-only batches. Each Set replaces only its whole optional named slot and may repair bad old values there; all other cursor controls/path/curves/slots/source/time fields stay. Exactly the existing saved primary recorded-cursor qualification, finite base scale/smoothing, unique target/owner/ref/focus/ancestor/track locks/live/pending/atomic rollback/one Undo/retry apply. No cursor file existence/read/probe/sidecar discovery/grant follows. Inspect adds optional cursor_decorations: required highlight and spotlight are explicit null for absent slots or closed objects; highlight has literal color and required nullable radius, spotlight required nullable radius and dim. Finite values use exact canonical saved f32 strings including -0/out-of-UI; each nonfinite scalar becomes explicit null without hiding the other values. Older missing outer field is unavailable. Raw metadata is independent of cursor-data readiness/edit permission. Existing radius/color schemas remain unchanged; only new cursor-prefixed argument is added. No renderer/device/file/output/settings authority is introduced."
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
    fn cursor_decoration_wire_raw_null_and_local_schema_keep_prior_radius_and_color_rules() {
        for wire in [
            json!({"edit":"set_clip_cursor_highlight","clip":"1","color":[1,2,3,0],"cursor_radius_millipixels":"8000"}),
            json!({"edit":"set_clip_cursor_spotlight","clip":"1","cursor_radius_millipixels":"600000","dim_ppm":"1000000"}),
            json!({"edit":"clear_clip_cursor_highlight","clip":"1"}),
            json!({"edit":"clear_clip_cursor_spotlight","clip":"1"}),
        ] {
            let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
            assert!(request(edit).validate().is_ok());
            for field in wire
                .as_object()
                .unwrap()
                .keys()
                .filter(|field| field.as_str() != "edit")
            {
                let mut bad = wire.clone();
                bad.as_object_mut().unwrap().remove(field);
                assert!(serde_json::from_value::<Edit>(bad).is_err());
            }
        }
        for wire in [
            json!({"edit":"set_clip_cursor_highlight","clip":"1","color":[1,2,3],"cursor_radius_millipixels":"8000"}),
            json!({"edit":"set_clip_cursor_spotlight","clip":"1","cursor_radius_millipixels":20000,"dim_ppm":"0"}),
            json!({"edit":"set_clip_cursor_spotlight","clip":"1","cursor_radius_millipixels":"020000","dim_ppm":"0"}),
            json!({"edit":"clear_clip_cursor_highlight","clip":"1","radius_millipixels":"8000"}),
        ] {
            assert!(serde_json::from_value::<Edit>(wire).is_err());
        }
        for edit in [
            Edit::SetClipCursorHighlight {
                clip: U64(1),
                color: [0; 4],
                cursor_radius_millipixels: U64(7999),
            },
            Edit::SetClipCursorHighlight {
                clip: U64(1),
                color: [0; 4],
                cursor_radius_millipixels: U64(200001),
            },
            Edit::SetClipCursorSpotlight {
                clip: U64(1),
                cursor_radius_millipixels: U64(19999),
                dim_ppm: U64(0),
            },
            Edit::SetClipCursorSpotlight {
                clip: U64(1),
                cursor_radius_millipixels: U64(600001),
                dim_ppm: U64(0),
            },
            Edit::SetClipCursorSpotlight {
                clip: U64(1),
                cursor_radius_millipixels: U64(20000),
                dim_ppm: U64(1000001),
            },
            Edit::ClearClipCursorHighlight { clip: U64(0) },
        ] {
            assert_eq!(
                request(edit).validate().unwrap_err().code,
                Code::InvalidEdit
            );
        }
        let old = json!({"id":"1","track":"2","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
        let row: ClipInfo = serde_json::from_value(old.clone()).unwrap();
        assert!(row.cursor_decorations.is_none());
        assert_eq!(serde_json::to_value(row).unwrap(), old);
        let raw = json!({"highlight":{"color":[1,2,3,0],"radius":null},"spotlight":{"radius":"-0","dim":null}});
        let dto: ClipCursorDecorations = serde_json::from_value(raw.clone()).unwrap();
        assert_eq!(serde_json::to_value(dto).unwrap(), raw);
        for field in ["highlight", "spotlight"] {
            let mut missing = raw.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<ClipCursorDecorations>(missing).is_err());
        }
        assert!(serde_json::from_value::<ClipCursorSpotlight>(json!({"radius":"1"})).is_err());
        assert!(serde_json::from_value::<ClipCursorHighlight>(json!({"color":[0,0,0,0]})).is_err());
        let saved = ct_model::cursor_effects::CursorEffects {
            highlight: Some(ct_model::cursor_effects::CursorHighlight {
                color: [1, 2, 3, 0],
                radius: f32::NAN,
            }),
            spotlight: Some(ct_model::cursor_effects::CursorSpotlight {
                radius: -0.0,
                dim: f32::INFINITY,
            }),
            ..Default::default()
        };
        assert_eq!(
            serde_json::to_value(ClipCursorDecorations::from_saved(&saved)).unwrap(),
            raw
        );
        let mut edit = json!({"properties":{"radius_millipixels":{"retained":true},"color":{"anyOf":[{"minItems":3},{"minItems":4}]}},"allOf":[{"retained":true}]});
        let before = edit.clone();
        extend(&mut edit);
        for (name, value) in before["properties"].as_object().unwrap() {
            assert_eq!(&edit["properties"][name], value);
        }
        assert_eq!(edit["allOf"][0], before["allOf"][0]);
        assert_eq!(edit["allOf"].as_array().unwrap().len(), 5);
        for rule in edit["allOf"].as_array().unwrap().iter().skip(1) {
            assert_eq!(rule["then"]["additionalProperties"], false);
        }
        let actual = super::super::tool();
        let schema =
            &actual["inputSchema"]["properties"]["command"]["properties"]["operations"]["items"];
        for tag in [
            "set_clip_cursor_highlight",
            "clear_clip_cursor_highlight",
            "set_clip_cursor_spotlight",
            "clear_clip_cursor_spotlight",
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
