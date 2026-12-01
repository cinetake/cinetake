use super::{Dialect, Issue, MAX_SAFE, Report, array, child, duration, string, uint};
use serde_json::Value;
use std::collections::BTreeMap;

pub(super) fn validate(medium: &Value, parent: &str, dialect: Dialect, report: &mut Report) {
    let value = &medium["provenance"];
    let at = child(parent, "provenance");
    let reasons = array(&value["reasons"]);
    let status = string(value, "status");
    if status == "synthetic" && (reasons.is_empty() || value.get("assertedBy").is_none())
        || status == "declaredNonSynthetic"
            && (!reasons.is_empty() || value.get("assertedBy").is_none())
        || status == "unknown" && (!reasons.is_empty() || value.get("segments").is_some())
    {
        report.push(Issue::error(
            "SEM-020",
            &at,
            "Provenance status, reasons, assertion or segments disagree.",
        ));
    }
    if value.get("segmentsComplete").is_some() && value.get("segments").is_none() {
        report.push(Issue::error(
            "SEM-020",
            &at,
            "segmentsComplete says something about segments that are absent.",
        ));
    }
    if status == "synthetic" {
        report.push(Issue::info(
            "SEM-020",
            &at,
            "Medium declares synthetic provenance.",
        ));
    }
    for (i, reason) in reasons.iter().enumerate() {
        if !["ai-voice", "ai-image", "ai-video", "ai-music", "ai-text"]
            .contains(&reason.as_str().expect("schema reason"))
        {
            report.push(Issue::warning(
                "SEM-024",
                &format!("{at}/reasons/{i}"),
                "Unknown provenance reason is retained unchanged.",
            ));
        }
    }
    let kind = string(medium, "kind");
    let length = duration(medium, dialect);
    let mut ends = BTreeMap::<String, u64>::new();
    for (i, segment) in array(&value["segments"]).iter().enumerate() {
        let pointer = format!("{at}/segments/{i}");
        let start = uint(segment, "start");
        let end = start + uint(segment, "duration"); // Two safe integers fit u64 exactly.
        let stream = &segment["stream"];
        let valid_stream = if stream.as_str() == Some("video") {
            kind == "video" || kind == "imageSequence"
        } else {
            let ordinal = stream.as_u64().expect("schema stream");
            kind == "audio" && ordinal == 0
                || kind == "video" && ordinal < array(&medium["audioStreams"]).len() as u64
        };
        let stream_key = stream.to_string();
        let old_end = ends.insert(stream_key, end);
        // A still or a font has no stream at all, so `valid_stream` already refuses
        // every segment of a medium that has no duration.
        if status != "synthetic"
            || !valid_stream
            || length.is_some_and(|d| u128::from(end) > d)
            || dialect == Dialect::ShotlistMeta1 && end > MAX_SAFE
            || old_end.is_some_and(|previous| start < previous)
            || array(&segment["reasons"])
                .iter()
                .any(|reason| !reasons.contains(reason))
        {
            report.push(Issue::error(
                "SEM-020",
                &pointer,
                "Invalid provenance segment stream, range, order or reasons.",
            ));
        }
    }
}
