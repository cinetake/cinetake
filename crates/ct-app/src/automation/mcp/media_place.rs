//! Close just the new place_media command; existing command schemas remain open.
use serde_json::{Value, json};

pub(super) fn extend(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let at = json!({"type":"string", "pattern":"^(?:0|[1-9][0-9]{0,18})$", "maxLength":19,
        "description":"Required nonnegative exact root timeline ticks for place_media, within signed64. No source/container offset, floating seconds or range normalization."});
    command["properties"]["media"] = super::unsigned_schema();
    command["properties"]["track"] = super::unsigned_schema();
    command["properties"]["at"] = at.clone();
    // This extension owns no generic command dispatcher and changes no old rule.
    let conditions = command
        .as_object_mut()
        .expect("command schema")
        .entry("allOf")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .expect("command conditions");
    conditions.push(json!({
        "if":{"properties":{"command":{"const":"place_media"}},"required":["command"]},
        "then":{"required":["command","media","track","at"],"properties":{
            "command":{"const":"place_media"}, "media":super::unsigned_schema(),
            "track":super::unsigned_schema(), "at":at
        },"additionalProperties":false}
    }));
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} place_media takes required canonical decimal-string media/track IDs and nonnegative signed64 root tick at. It places one matching successful approved import from this enabled session on one existing unique unlocked nonmagnetic root track. Saved metadata or an Open grant alone is not source approval. Matching Ready metadata/generation and a free valid span are required. It reuses ordinary first GLOBAL stream bindings and normal known moving or five-second still duration; no re-probe, source override, track creation, overlap/repacking or child-focus placement. Success returns media_placed with fresh document, media, track, new clip, exact start and duration, with one Undo and exact retry receipt. Selection/playhead/range and existing clips remain unchanged; current refs/owner/live/pending/job/keyboard/locks still guard the operation. No autoplay, capture, path argument or device access."
    ));
    with_audio(command);
    in_focus(command);
}

// Preserve the original default command's schema/help/admission; add one explicit variant.
fn with_audio(command: &mut Value) {
    let at = command["properties"]["at"].clone();
    command["properties"]["audio_stream"] = super::unsigned_schema();
    let conditions = command["allOf"].as_array_mut().expect("command conditions");
    conditions.push(json!({
        "if":{"properties":{"command":{"const":"place_media_with_audio"}},"required":["command"]},
        "then":{"required":["command","media","track","at","audio_stream"],"properties":{
            "command":{"const":"place_media_with_audio"}, "media":super::unsigned_schema(),
            "track":super::unsigned_schema(), "at":at, "audio_stream":super::unsigned_schema()
        },"additionalProperties":false}
    }));
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} place_media_with_audio adds required audio_stream as one canonical unsigned decimal GLOBAL audio index to media/track/at. It uses the same successful approved-import source authority, root destination, current refs, Ready metadata/generation, locks, free checked span, live/pending/job/keyboard guards and one Undo/retry route. Only ordinary moving audio/video with that existing valid mono/stereo audio stream is admitted; other unsupported audio layouts may remain in metadata. Stills, missing/duplicate/cross-kind stream identities, null/detach/attach, automatic fallback and path arguments refuse. The first saved GLOBAL video stays ordinary and only the newly created clip's saved audio binding differs; no existing clip or source metadata is changed. The default place_media and selected-clip chooser remain unchanged. It returns media_placed; fresh Inspect observes the saved binding. No ASR override/duration cap, re-probe, source acquisition, capture or device permission is added."
    ));
}

// Keep both existing root command schemas/help unchanged; local scope is opt-in.
fn in_focus(command: &mut Value) {
    let audio = json!({"oneOf":[
        {"type":"object","required":["mode"],"properties":{"mode":{"const":"first"}},"additionalProperties":false},
        {"type":"object","required":["mode","index"],"properties":{"mode":{"const":"global"},"index":super::unsigned_schema()},"additionalProperties":false}
    ]});
    command["properties"]["audio"] = audio.clone();
    let local_at = json!({"type":"string", "pattern":"^(?:0|[1-9][0-9]{0,18})$", "maxLength":19,
        "description":"Exact nonnegative CURRENT composition ticks for place_media_in_focus; never an implicit root/source time."});
    command["allOf"].as_array_mut().expect("command conditions").push(json!({
        "if":{"properties":{"command":{"const":"place_media_in_focus"}},"required":["command"]},
        "then":{"required":["command","media","track","at","audio"],"properties":{
            "command":{"const":"place_media_in_focus"},"media":super::unsigned_schema(),"track":super::unsigned_schema(),"at":local_at,"audio":audio
        },"additionalProperties":false}
    }));
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} place_media_in_focus is a separate NON-root placement command taking required media/track/at/audio. media is an approved successful session import ID; track is one unique existing unlocked nonmagnetic saved TrackId in the CURRENT composition; at is exact nonnegative LOCAL ticks. Required audio is a strict object mode:first or mode:global with required canonical unsigned GLOBAL index. First keeps ordinary default/still admission; global keeps moving mono/stereo admission, with no detach/attach/fallback. Both old root-only placement commands retain every refusal. Current refs/owner/Busy/live/pending/jobs/keyboard/source/Ready/cache guards and one Undo/retry remain. The incoming end must fit the old checked composition end and all Root wrappers must already be a safe unchanged refresh_group_lengths fixed point. No wrapper resizing/normalization, arbitrary focus path, repacking, old-clip write, caption-follow, new source grant, picker or ASR cap is added. Existing media_placed reports LOCAL start/duration and fresh child-focus document; ordinary owned-preview teardown may restore its prior range."
    ));
}
