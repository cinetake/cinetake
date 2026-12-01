//! Add only the two constant picture-scalar variants to the existing MCP schema.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let scale = json!({
        "type":"string", "pattern":"^(?:[1-9][0-9]{4,6}|1[0-9]{7}|20000000)$", "maxLength":8,
        "description":"Required for set_clip_scale: canonical integer PPM10000..20000000. Only constant picture scale; saved f32 is integer cast divided by1000000, so nearby large PPM values may coincide. Authored scale keys and locks refuse even equality."
    });
    let rotation = json!({
        "type":"string", "pattern":"^(?:0|-?(?:[1-9][0-9]{0,5}|[12][0-9]{6}|3[0-5][0-9]{5}|3600000))$", "maxLength":8,
        "description":"Required for set_clip_rotation: canonical signed integer millidegrees -3600000..3600000. Only constant picture rotation; saved f32 degrees use integer cast divided by1000. Authored rotation keys and locks refuse even equality; equal zero retains saved -0."
    });
    edit["properties"]["scale_ppm"] = scale.clone();
    edit["properties"]["millidegrees"] = rotation.clone();
    let conditions = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    conditions.push(json!({
        "if":{"properties":{"edit":{"const":"set_clip_scale"}},"required":["edit"]},
        "then":{"required":["edit","clip","scale_ppm"],"properties":{
            "edit":{"const":"set_clip_scale"}, "clip":super::unsigned_schema(), "scale_ppm":scale
        },"additionalProperties":false}
    }));
    conditions.push(json!({
        "if":{"properties":{"edit":{"const":"set_clip_rotation"}},"required":["edit"]},
        "then":{"required":["edit","clip","millidegrees"],"properties":{
            "edit":{"const":"set_clip_rotation"}, "clip":super::unsigned_schema(), "millidegrees":rotation
        },"additionalProperties":false}
    }));
}
