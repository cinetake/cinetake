//! Additional fixed host-selected profile; no new wire fields or codec options.
use serde_json::{Value, json};
pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"].as_str().expect("command help");
    command["description"] = json!(format!(
        "{old} Grants.export_profile also admits software_mkv, selected ONLY by the visible app's exact new .mkv destination approval. export_start remains opaque grant only, never path/profile/options/codec/range/selection. Fixed ordinary software Format::MkvH264: Matroska, libx264 High quality20/medium/single pass, AAC192000bps target/48000Hz stereo, full ROOT/original media with exact current canvas/FPS, explicit BurnIn captions and enabled ordinary resolved-marker chapters. No rescaling or FPS cap; normal dimension/rate/source validation remains. Positive checked ROOT end and wide frame-clock preflight precede legacy conversion/worker: N=num,D=den*TPS,F=floor(end*N/D),R=round(F*D/N),P=F+(R<end),E=round(P*D/N); F/R/P/E must fit signed64. Existing partial-frame and per-frame audio clock/padding/stream-start behavior remain; no universal zeroPTS, lossless, exact duration, output-count or memory claim. No unrelated speech/GIF/RIFF/FLAC cap applies. Same captured ROOT, owner/ref/Busy/live/pending/keyboard/human-work guards, pinned one-use destination/source-alias checks/staged no-clobber publication/rollback, exact retry and owned ExportRun/status/cancel/actual Join remain. Cooperative cancellation retains worker/destination until joined; ordinary UI export Drop stays nonblocking. Export edits no Project/source bytes/history/settings/UI."
    ));
}
