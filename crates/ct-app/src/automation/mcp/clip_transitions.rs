//! Closed existing transition families and exact edge clocks, not effect code.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let mut kinds = Vec::new();
    for kind in [
        "fade",
        "fade_through_black",
        "fade_through_white",
        "zoom",
        "iris",
        "blur",
    ] {
        kinds.push(json!({"type":"object","required":["kind"],"properties":{"kind":{"const":kind}},"additionalProperties":false}));
    }
    for kind in ["slide", "push", "wipe", "cube", "page_flip"] {
        kinds.push(json!({"type":"object","required":["kind","direction"],"properties":{"kind":{"const":kind},"direction":{"type":"string","enum":["left","right","up","down"]}},"additionalProperties":false}));
    }
    let transition = json!({"type":"object","required":["kind","duration","easing"],"properties":{"kind":{"oneOf":kinds},"duration":{"type":"string","pattern":"^(?:[1-9][0-9]{0,8}|[1-6][0-9]{9}|70[0-4][0-9]{7}|705[0-5][0-9]{6}|7056000000)$","maxLength":10},"easing":{"anyOf":[{"type":"null"},{"type":"string","enum":["linear","ease_in","ease_out","ease_in_out","hold"]}]}},"additionalProperties":false});
    edit["properties"]["transition"] = transition.clone();
    let edge = json!({"type":"string","enum":["start","end"]});
    let conditions = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    conditions.push(json!({"if":{"properties":{"edit":{"const":"set_clip_transition"}},"required":["edit"]},"then":{"required":["edit","clip","edge","transition"],"properties":{"edit":{"const":"set_clip_transition"},"clip":super::unsigned_schema(),"edge":edge.clone(),"transition":transition},"additionalProperties":false}}));
    conditions.push(json!({"if":{"properties":{"edit":{"const":"clear_clip_transition"}},"required":["edit"]},"then":{"required":["edit","clip","edge"],"properties":{"edit":{"const":"clear_clip_transition"},"clip":super::unsigned_schema(),"edge":edge},"additionalProperties":false}}));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} Inspect clip rows add optional transitions with BOTH required nullable start/end values. A present value is a closed object with kind (nested closed tagged kind object), duration (exact canonical signed-i64 saved ticks) and REQUIRED nullable easing. Older missing is unavailable, not absent edges. Raw negative/zero/large durations and exact saved kind/easing are observed without source/fit/permission or rendering-validity inference. set_clip_transition requires clip, edge start/end, and transition. It admits existing fade/fade_through_black/fade_through_white/zoom/iris/blur kinds without direction, or slide/push/wipe/cube/page_flip with required left/right/up/down direction. Required easing is null for historical smoothing or linear/ease_in/ease_out/ease_in_out/hold. Positive exact duration is at most7056000000ticks (10s), not frame aliases or floats; core additionally checks exact target/paired-neighbor fit and refuses clamp/unsupported cases. clear_clip_transition takes only clip and edge. The core retains normal source/unique-target/locks/owner/ref/Busy/live/pending/E22 correction/nonroot fixed-point/atomic one Undo/retry behavior. Existing model/effect rendering and other unrequested state are unchanged; no arbitrary effect/code, path/acquisition/device/output authority is added."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transition_schema_keeps_existing_edge_and_closes_nested_family_and_nullable_fields() {
        let mut schema = json!({"properties":{},"allOf":[]});
        super::super::clip_trim::extend(&mut schema);
        let before = schema.clone();
        extend(&mut schema);
        let rules = schema["allOf"].as_array().unwrap();
        assert_eq!(rules[0], before["allOf"][0]);
        assert_eq!(schema["properties"]["edge"], before["properties"]["edge"]);
        let set = &rules[1]["then"];
        assert_eq!(
            set["required"],
            json!(["edit", "clip", "edge", "transition"])
        );
        assert_eq!(set["additionalProperties"], false);
        let nested = &set["properties"]["transition"];
        assert_eq!(nested["required"], json!(["kind", "duration", "easing"]));
        assert_eq!(nested["additionalProperties"], false);
        let kinds = nested["properties"]["kind"]["oneOf"].as_array().unwrap();
        assert_eq!(kinds.len(), 11);
        assert_eq!(
            kinds
                .iter()
                .filter(|kind| kind["required"].as_array().unwrap().len() == 2)
                .count(),
            5
        );
        assert_eq!(
            rules[2]["then"]["required"],
            json!(["edit", "clip", "edge"])
        );
        assert_eq!(rules[2]["then"]["additionalProperties"], false);
    }
}
