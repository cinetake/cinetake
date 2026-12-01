//! Extend only the existing constant-pitch edit; typed service guards stay authoritative.
use serde_json::{Value, json};

use super::protocol;

pub(super) fn extend(edit: &mut Value) {
    let pitch = json!({
        "type":"string", "pattern":"^(?:0|-?(?:[1-9][0-9]{0,3}|1[01][0-9]{3}|12000))$",
        "maxLength":6,
        "description":format!(
            "Required canonical signed integer millisemitones from {} through {}. 1000 is one semitone; 12000 is one octave. Bounds precede ordinary f32(millisemitones)/1000 conversion, without a floating argument, clamp or keep_pitch change.",
            protocol::MIN_CLIP_PITCH_MILLISEMITONES, protocol::MAX_CLIP_PITCH_MILLISEMITONES
        )
    });
    edit["properties"]["millisemitones"] = pitch.clone();
    edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions")
        .push(json!({
            "if":{"properties":{"edit":{"const":"set_clip_pitch"}},"required":["edit"]},
            "then":{"required":["edit","clip","millisemitones"],"properties":{
                "edit":{"const":"set_clip_pitch"},"clip":super::unsigned_schema(),"millisemitones":pitch
            },"additionalProperties":false}
        }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} Inspect clip rows include optional audio_pitch for only the containing clip's raw saved audio.pitch scalar. New replies include finite with required semitones as a canonical finite f32 string, retaining -0 and finite legacy out-of-domain values, or invalid for a nonfinite scalar. Older missing is unavailable. Pitch is not an animation channel; there is no custom state, source lookup, effective/measured frequency or permission inference. set_clip_pitch is an edit_batch operation with required canonical unsigned clip and signed millisemitones strings. Bounds are -12000 through 12000 before ordinary f32(millisemitones)/1000 conversion; 1000 is one semitone, 12000 one octave. It addresses one unique CURRENT-focused unlocked has_audio clip and changes only audio.pitch. Volume base/keys, fades/effects, keep_pitch, speed, source/streams/time/sync and every other channel remain unchanged. No normalization, implicit keep_pitch toggle, authored-volume-key refusal, floating argument or partner expansion is introduced. Equal admitted resulting f32 values are true no-ops retaining original bits/history/async authority; valid explicit replacement can repair invalid legacy pitch. Existing strong current refs, Busy/live/pending/locks, non-root checked unchanged Root-wrapper fixed point, atomic rollback, one Undo, exact retry and changed notifications remain authoritative. No device access, source ASR override, path argument or new output permission is added."
    ));
}
