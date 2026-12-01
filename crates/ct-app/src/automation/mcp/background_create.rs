//! Exact model-default procedural background, separate from device-frame kinds.
use serde_json::{Value, json};
const KINDS: [&str; 6] = ["gradient", "radial", "flow", "waves", "stripes", "bokeh"];
pub(super) fn extend(edit: &mut Value) {
    // DeviceFrame's existing global kind is a string union. Broaden only that
    // enum; its old closed local condition remains exactly the original five.
    let choices = edit["properties"]["kind"]["enum"]
        .as_array_mut()
        .expect("existing device kind enum");
    for kind in KINDS {
        let value = json!(kind);
        if !choices.contains(&value) {
            choices.push(value);
        }
    }
    let ticks = json!({"type":"string","pattern":"^(0|[1-9][0-9]*)$","maxLength":19});
    let mut track = super::unsigned_schema();
    track["pattern"] = json!("^[1-9][0-9]*$");
    edit["allOf"].as_array_mut().expect("existing edit conditions").push(json!({
        "if":{"properties":{"edit":{"const":"add_background"}},"required":["edit"]},
        "then":{"required":["edit","track","start","duration","kind"],"properties":{
            "edit":{"const":"add_background"},"track":track,"start":ticks.clone(),"duration":ticks,
            "kind":{"type":"string","enum":KINDS}
        },"additionalProperties":false}
    }));
}
pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} add_background requires ONLY track,start,duration,kind. Track is a positive canonical saved ROOT track ID STRING; start/duration are canonical signed-i64 tick STRINGs, start>=0,duration>=1ms and wide-checked representable end. Kind is exactly lowercase gradient/radial/flow/waves/stripes/bokeh. It constructs Background::new of that model kind: colors [[38,52,120,255],[112,64,160,255],[232,110,120,255]], background speed1, scale1, angle30degrees, without gallery preset or project theme inference. Clip source-in is0, source-length unknown/None, with ordinary Clip::new defaults. Destination must be one unique existing unlocked NONMAGNETIC root track and exact free interval, no fallback/new tracks/repacking. Private ordinary insert_clip candidate must preserve all other clips/track metadata/manual captions/lane markers/camera exactly; collateral normalization refuses atomically. Result returns its fresh clip ID, no automatic selection/seek/UI range/clipboard/settings changes. Normal owner/ref/Busy/live/pending/locks/atomic one Undo/exact retry/notifications remain. No resources, file/path/device/output grant, rendering policy, new model/schema/dependency/locale or acquisition. Existing global kind string union contains both DeviceFrame and Background values, but each operation's closed local kind enum remains strict."
    ));
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn background_kind_global_union_keeps_device_local_enum_and_closes_new_defaults_only_input() {
        let mut edit = json!({"properties":{"start":super::super::signed_schema(),"duration":super::super::duration_schema()},"allOf":[]});
        super::super::clip_device_frame::extend(&mut edit);
        let before = edit.clone();
        extend(&mut edit);
        for (name, value) in before["properties"].as_object().unwrap() {
            if name != "kind" {
                assert_eq!(&edit["properties"][name], value);
            }
        }
        assert_eq!(
            edit["properties"]["kind"]["type"],
            before["properties"]["kind"]["type"]
        );
        let old = before["properties"]["kind"]["enum"].as_array().unwrap();
        let union = edit["properties"]["kind"]["enum"].as_array().unwrap();
        assert_eq!(&union[..old.len()], old.as_slice());
        assert_eq!(union.len(), 11);
        let prior = before["allOf"].as_array().unwrap();
        let rules = edit["allOf"].as_array().unwrap();
        assert_eq!(&rules[..prior.len()], prior.as_slice());
        let add = &rules.last().unwrap()["then"];
        assert_eq!(
            add["required"],
            json!(["edit", "track", "start", "duration", "kind"])
        );
        assert_eq!(add["additionalProperties"], false);
        assert_eq!(add["properties"].as_object().unwrap().len(), 5);
        assert_eq!(
            add["properties"]["kind"],
            json!({"type":"string","enum":KINDS})
        );
        assert_eq!(
            rules[0]["then"]["properties"]["kind"]["enum"],
            json!(["laptop", "monitor", "phone", "tablet", "browser"])
        );
        let tool = super::super::tool();
        let actual =
            &tool["inputSchema"]["properties"]["command"]["properties"]["operations"]["items"];
        assert!(
            actual["properties"]["edit"]["enum"]
                .as_array()
                .unwrap()
                .contains(&json!("add_background"))
        );
        assert!(
            actual["allOf"]
                .as_array()
                .unwrap()
                .iter()
                .any(|rule| rule["if"]["properties"]["edit"]["const"] == "add_background")
        );
    }
}
