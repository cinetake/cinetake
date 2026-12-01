//! Describe the host-granted HTML delivery; the wire start command stays unchanged.
use serde_json::{Value, json};

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} Grants includes optional export_profile: strict string software_mp4, offline_html or scorm12_preview for an active host-granted export destination. Older missing is unavailable, never an inferred delivery choice; no active export grant has no profile. The user chooses one exact new export destination in the app. A new unused grant replaces the old export grant and ID. export_start is UNCHANGED and accepts only the opaque grant, never a client profile/format/path/codec/range/options field. The app's offline_html profile exports the entire ROOT project at its current canvas and frame rate using software H.264/AAC, existing offline HTML player/TOC, accepted quizzes/hotspots and browser Soft captions. Soft cues are literal embedded metadata installed as native VTTCue/TextTrack by the bundled player, not a new wire caption format. Source/title/language are captured at Start. The offline_html profile adds no SCORM/XML, external URL/JS input, preset/settings edit, recording/device or shader/source authority is added. The existing original-media renderer, no-clobber publication, source/destination alias checks/pins, one-use grant, current owner/ref/busy/live/pending guards, same owned export job/status/cancel/retirement and exact retry remain authoritative. Invalid training/caption/profile content uses the existing delivery refusal; a grant is not export-readiness validation. Export never changes the document, history, selection or view. Native calls retain their cooperative-cancellation limits; this is not browser/LMS or packaged GUI acceptance."
    ));
}
