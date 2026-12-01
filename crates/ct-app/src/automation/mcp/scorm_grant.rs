//! Explicit host grant for the installed single-SCO SCORM 1.2 Preview delivery.
use serde_json::{Value, json};

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} export_profile also admits the strict string scorm12_preview for an exact new ZIP destination explicitly approved in the app. Together with software_mp4 and offline_html these are the three host-granted profiles, never a client selector. A successful new approval replaces the single unused export grant and ID; failed approval retains it. export_start still accepts only the opaque grant, not a path/profile/format/range/options field. scorm12_preview reuses the INSTALLED SCORM 1.2 Preview delivery: entire ROOT content, current canvas/FPS, software H.264/AAC, TOC, accepted training and Soft captions, ZIP32 with one SCO launched by index.html and the existing local runtime resources. The same shared export job/snapshot, source/destination checks/pins, no-clobber, current-owner/ref/busy/live/pending guards, exact retry, cancellation and actual worker-retirement custody remain. This is PREVIEW: supporting XML control-file rights/provenance and actual LMS acceptance remain pending. No supporting XML control files are acquired or bundled, no new runtime/renderer is introduced, and no conformance/full-SCORM/LMS/browser or packaged-GUI claim is added. A grant is not export-readiness validation, a project/settings edit or new source/device/code/output-option authority. offline_html remains ordinary offline HTML; only explicit scorm12_preview approval selects this Preview package."
    ));
}
