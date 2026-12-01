//! Background-only complete motion slot; old clip-speed condition stays intact.
use serde_json::{Value, json};
pub(super) fn extend(edit: &mut Value) {
    let speed = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,5}|[12][0-9]{6}|3000000)$"});
    let scale = json!({"type":"string","pattern":"^(?:2[5-9][0-9]{4}|[3-9][0-9]{5}|[1-3][0-9]{6}|4000000)$"});
    let angle = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,4}|[12][0-9]{5}|3[0-5][0-9]{4}|360000)$"});
    // Keep the established clip-speed property exact. Background speed includes
    // zero, so it has its own wire property and cannot widen old client bounds.
    edit["properties"]
        .as_object_mut()
        .expect("existing edit properties")
        .entry("motion_speed_ppm")
        .or_insert_with(|| speed.clone());
    // Existing set_clip_scale union10000..20000000 already contains this subset.
    edit["properties"]
        .as_object_mut()
        .expect("existing edit properties")
        .entry("scale_ppm")
        .or_insert_with(|| scale.clone());
    edit["properties"]["angle_millidegrees"] = angle.clone();
    edit["allOf"].as_array_mut().expect("existing edit conditions").push(json!({
        "if":{"properties":{"edit":{"const":"set_background_motion"}},"required":["edit"]},
        "then":{"required":["edit","clip","motion_speed_ppm","scale_ppm","angle_millidegrees"],"properties":{
            "edit":{"const":"set_background_motion"},"clip":{"type":"string","pattern":"^[1-9][0-9]*$"},
            "motion_speed_ppm":speed,"scale_ppm":scale,"angle_millidegrees":angle},"additionalProperties":false}}));
}
pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} set_background_motion requires an existing unique current-focus Background clip and ALL motion_speed_ppm0..3000000, scale_ppm250000..4000000, angle_millidegrees0..360000 as canonical unsigned decimal strings. Stores speed/scale divided by1000000 and clockwise degrees divided by1000 without clamp, wrapping or defaults. Angle is stored on all six kinds; the current Radial/Flow/Bokeh pattern need not use it. Only these three fields change; kind, colors and all other data remain. Inspect background_motion is optional (older omission unavailable): none for other sources or saved with ALL required speed/scale/angle, each canonical raw finite f32 string (including -0/out-of-range) or null for nonfinite. Raw metadata gives no renderer, sampling, validity or edit permission. Normal owner/ref/Busy/live/pending/ancestor and track locks, fixed-point focus guard, atomic rollback/one Undo/retry/noop rules apply. No new source, path, shader, schema, settings, file or acquisition authority."
    ));
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    #[test]
    fn background_motion_keeps_existing_clip_speed_schema_exact_with_its_own_zero_speed_field() {
        let tool = super::super::tool();
        let edit =
            &tool["inputSchema"]["properties"]["command"]["properties"]["operations"]["items"];
        assert_eq!(edit["properties"]["speed_ppm"]["type"], "string");
        assert_eq!(
            edit["properties"]["speed_ppm"]["pattern"],
            "^(?:[1-9][0-9]{5,6}|10000000)$"
        );
        let rule = edit["allOf"]
            .as_array()
            .unwrap()
            .iter()
            .find(|rule| rule["if"]["properties"]["edit"]["const"] == "set_background_motion")
            .unwrap();
        assert!(
            rule["then"]["required"]
                .as_array()
                .unwrap()
                .contains(&json!("motion_speed_ppm"))
        );
        assert!(rule["then"]["properties"]["speed_ppm"].is_null());
        assert_eq!(
            rule["then"]["properties"]["motion_speed_ppm"],
            edit["properties"]["motion_speed_ppm"]
        );
        assert_eq!(rule["then"]["additionalProperties"], false);
        assert_eq!(
            edit["properties"]["motion_speed_ppm"]["pattern"],
            "^(?:0|[1-9][0-9]{0,5}|[12][0-9]{6}|3000000)$"
        );
    }
}
