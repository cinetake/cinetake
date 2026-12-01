//! Expose only the existing whole track-ducking configuration and explicit clear.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let depth = json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,3}|[1-3][0-9]{4}|40000)$","maxLength":5});
    let threshold = json!({"type":"string","pattern":"^-(?:[1-6][0-9]{4}|70000)$","maxLength":6});
    let attack =
        json!({"type":"string","pattern":"^(?:[5-9]|[1-9][0-9]{1,2}|1000)$","maxLength":4});
    let release = json!({"type":"string","pattern":"^(?:[5-9][0-9]|[1-9][0-9]{2}|[1-4][0-9]{3}|5000)$","maxLength":4});
    for (key, schema) in [
        ("depth_millidb", &depth),
        ("threshold_millidb", &threshold),
        ("attack_ms", &attack),
        ("release_ms", &release),
    ] {
        edit["properties"][key] = schema.clone();
    }
    let conditions = edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions");
    conditions.push(json!({
        "if":{"properties":{"edit":{"const":"set_track_ducking"}},"required":["edit"]},
        "then":{"required":["edit","track","depth_millidb","threshold_millidb","attack_ms","release_ms"],"properties":{
            "edit":{"const":"set_track_ducking"},"track":super::unsigned_schema(),
            "depth_millidb":depth,"threshold_millidb":threshold,
            "attack_ms":attack,"release_ms":release
        },"additionalProperties":false}
    }));
    conditions.push(json!({
        "if":{"properties":{"edit":{"const":"clear_track_ducking"}},"required":["edit"]},
        "then":{"required":["edit","track"],"properties":{
            "edit":{"const":"clear_track_ducking"},"track":super::unsigned_schema()
        },"additionalProperties":false}
    }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} InspectTracks rows include optional ducking describing only the containing track's saved configuration: state none, finite with required depth_db/threshold_db/attack_ms/release_ms as canonical finite f32 strings, or invalid if any member is nonfinite. New replies include it; older missing is unknown. Raw -0 and finite legacy out-of-range values remain literal, not measured DSP, validity or setter-permission claims. set_track_ducking is an edit_batch operation with required canonical decimal-string track, depth_millidb0..40000, threshold_millidb-70000..-10000, attack_ms5..1000 and release_ms50..5000. Domains precede conversion: dB fields store f32(integer)/1000, millisecond fields exact f32 integers. It replaces only that track's entire existing ducking configuration; there are no defaults, partial updates or clamp. clear_track_ducking requires only the saved track ID and removes only its ducking. Both resolve one unique CURRENT-focused TrackId, never a row/global fallback; target/scope/ancestor locks and existing busy/live/pending guards refuse before equality. Non-root scalar edits preserve the checked unchanged Root-wrapper fixed point. A valid full set or clear may explicitly replace invalid target ducking, without repairing unrelated metadata. Equal admitted settings/clear are true no-ops preserving saved bits, history and jobs. Atomic rollback, one Undo, current document/owner/focus and exact retry remain authoritative. Other saved track/clip/source/gain/mute/settings/selection/time fields stay; audible output on ducked tracks changes under the existing detector driven by all nondriven unmuted tracks. No new DSP, file/device/source recognition or export-path authority is introduced."
    ));
}
