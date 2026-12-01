//! Document the video presets selected through the local approval UI.
use serde_json::{Value, json};

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"].as_str().expect("command help");
    command["description"] = json!(format!(
        "{old} Grants.export_profile may also be software_hevc (.mp4, software HEVC/AAC), software_av1 (.mp4, software AV1/AAC), or software_prores (.mov, software ProRes/PCM). Only the visible app can approve the exact new destination and choose its fixed preset. export_start still takes only the opaque grant and a fresh document reference. These ordinary presets export the full root timeline at its current canvas and frame rate, using original media, BurnIn captions and ordinary marker chapters. Checked frame clocks precede worker launch. Shared retry, status, cancellation, joined retirement and staged no-clobber publication apply."
    ));
}
