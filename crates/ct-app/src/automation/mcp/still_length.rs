//! Existing still resize, reusing the established frame-hold length admission.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    // frame_holds::extend runs first. Reuse its exact existing minimum/grammar;
    // never broaden the global length or any prior conditional for this edit.
    let length = edit["properties"]
        .as_object()
        .expect("edit properties")
        .get("length")
        .expect("existing frame-hold length schema")
        .clone();
    let mut clip = super::unsigned_schema();
    clip["pattern"] = json!("^[1-9][0-9]*$");
    edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions")
        .push(json!({
            "if":{"properties":{"edit":{"const":"set_still_length"}},"required":["edit"]},
            "then":{"required":["edit","clip","length"],"properties":{
                "edit":{"const":"set_still_length"},"clip":clip,"length":length
            },"additionalProperties":false}
        }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    let minimum = ct_model::timeline::MIN_CLIP_DURATION.ticks();
    command["description"] = json!(format!(
        "{old} set_still_length is an edit_batch operation requiring ONLY clip and length: one positive canonical saved ClipId STRING and required signed-i64 tick STRING length>={minimum} (the existing minimum clip duration). It exposes Timeline::set_still_length for an existing eligible still, including frame-hold stills; it is not normal-speed TrimClip or visual SetClipFreezeRegion. No caller FPS, source/path/options, selection or settings arguments. Initial runtime writes require ROOT focus and the same bounded root inventory/checked headroom; Group, Lottie and nonempty locked tracks refuse before global time insertion/removal. Ordinary model behavior also resizes aligned stills whose starts differ by less than1ms and whose old lengths match. Result returns clip plus stills: the complete admitted affected still IDs, chosen-first then timeline order, not every clip/caption/marker moved by global insertion/removal. Exact admitted same length is a true no-op AFTER authority/lock/source guards, without model normalization/history/notification/cancellation. Changed length uses normal model global-time, caption/marker, source-pause and packing behavior, one atomic batch Undo and exact retry. No implicit selection of returned IDs, seek/range/settings/source grant/resource/file/device/output or schema authority is added. Existing strong owner/ref/Busy/live/pending guard and owned-preview teardown semantics remain."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn still_length_schema_reuses_frame_hold_minimum_and_keeps_all_prior_conditions() {
        let mut edit = json!({"properties":{
            "clip":super::super::unsigned_schema(),"time":super::super::signed_schema(),
            "edge":{"type":"string","enum":["start","end"]},"clips":{"retained":true}
        },"allOf":[{"retained":"old conditional"}]});
        super::super::frame_holds::extend(&mut edit);
        let before = edit.clone();
        extend(&mut edit);
        assert_eq!(edit["properties"], before["properties"]);
        let old_rules = before["allOf"].as_array().unwrap();
        let rules = edit["allOf"].as_array().unwrap();
        assert_eq!(&rules[..old_rules.len()], old_rules.as_slice());
        assert_eq!(rules.len(), old_rules.len() + 1);
        let rule = &rules.last().unwrap()["then"];
        assert_eq!(rule["required"], json!(["edit", "clip", "length"]));
        assert_eq!(rule["properties"].as_object().unwrap().len(), 3);
        assert_eq!(rule["additionalProperties"], false);
        assert_eq!(rule["properties"]["clip"]["type"], "string");
        assert_eq!(rule["properties"]["clip"]["pattern"], "^[1-9][0-9]*$");
        assert_eq!(rule["properties"]["length"], before["properties"]["length"]);
        let mut tool = json!({"inputSchema":{"properties":{"command":{"description":"old help","properties":{"operations":{"items":edit}}}}}});
        let old_properties = tool["inputSchema"]["properties"]["command"]["properties"].clone();
        describe(&mut tool);
        assert_eq!(
            tool["inputSchema"]["properties"]["command"]["properties"],
            old_properties
        );
        assert!(
            tool["inputSchema"]["properties"]["command"]["description"]
                .as_str()
                .unwrap()
                .starts_with("old help ")
        );
        let connected = super::super::tool();
        let actual =
            &connected["inputSchema"]["properties"]["command"]["properties"]["operations"]["items"];
        assert!(
            actual["properties"]["edit"]["enum"]
                .as_array()
                .unwrap()
                .contains(&json!("set_still_length"))
        );
        let conditions = actual["allOf"].as_array().unwrap();
        let added = conditions
            .iter()
            .find(|rule| rule["if"]["properties"]["edit"]["const"] == "set_still_length")
            .unwrap();
        assert_eq!(
            added["then"]["properties"]["length"],
            actual["properties"]["length"]
        );
        for tag in ["freeze_frame", "hold_frames"] {
            let old = conditions
                .iter()
                .find(|rule| rule["if"]["properties"]["edit"]["const"] == tag)
                .unwrap();
            assert_eq!(
                old["then"]["properties"]["length"],
                added["then"]["properties"]["length"]
            );
        }
    }
}
