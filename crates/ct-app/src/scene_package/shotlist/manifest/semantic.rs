//! Metadata-only semantic admission. No path is opened and no media is decoded.

use super::super::report::{Issue, Report};
use super::DIALECT;
use crate::scene_package::reader::{
    features,
    json::child,
    semantic::{array, canvas_rates, media as declared_media, string, uint},
};
use serde_json::Value;
use std::collections::BTreeSet;

pub(super) fn validate(root: &Value, report: &mut Report) {
    for namespace in ["media", "scenes", "shots"] {
        let mut ids = BTreeSet::new();
        for (i, entry) in array(&root[namespace]).iter().enumerate() {
            if !ids.insert(string(entry, "id")) {
                report.push(Issue::error(
                    "SEM-001",
                    &format!("/{namespace}/{i}/id"),
                    "Duplicate identifier in this namespace.",
                ));
            }
        }
    }
    let media = declared_media(root, DIALECT, report);
    canvas_rates(&root["canvas"], report);
    let scenes: BTreeSet<_> = array(&root["scenes"])
        .iter()
        .map(|scene| string(scene, "id"))
        .collect();
    let mut used_media = BTreeSet::new();
    for namespace in ["scenes", "shots"] {
        let mut orders = BTreeSet::new();
        for (i, item) in array(&root[namespace]).iter().enumerate() {
            let at = format!("/{namespace}/{i}");
            if !orders.insert(uint(item, "order")) {
                report.push(Issue::error(
                    "SEM-027",
                    &child(&at, "order"),
                    "Order is not unique in its namespace.",
                ));
            }
            if namespace != "shots" {
                continue;
            }
            if let Some(scene) = item.get("sceneId").and_then(Value::as_str)
                && !scenes.contains(scene)
            {
                report.push(Issue::error(
                    "SEM-027",
                    &child(&at, "sceneId"),
                    "Shot references an absent scene.",
                ));
            }
            if let Some(reference) = item.get("referenceMediaId").and_then(Value::as_str) {
                used_media.insert(reference);
                match media.get(reference) {
                    None => report.push(Issue::error(
                        "SEM-004",
                        &child(&at, "referenceMediaId"),
                        "Shot references an absent medium.",
                    )),
                    Some(medium) if string(medium, "kind") != "image" => report.push(Issue::error(
                        "SEM-005",
                        &child(&at, "referenceMediaId"),
                        "A shot reference must be a still image.",
                    )),
                    Some(_) => {}
                }
            }
        }
    }
    for (i, item) in array(&root["media"]).iter().enumerate() {
        if !used_media.contains(string(item, "id")) {
            report.push(Issue::warning(
                "SEM-033",
                &format!("/media/{i}"),
                "Medium is not referenced by a shot.",
            ));
        }
    }
}

pub(super) fn features(root: &Value, report: &mut Report) {
    let required: BTreeSet<_> = array(&root["requiredFeatures"])
        .iter()
        .map(|v| v.as_str().expect("schema feature"))
        .collect();
    for (i, value) in array(&root["optionalFeatures"]).iter().enumerate() {
        let name = value.as_str().expect("schema feature");
        let at = format!("/optionalFeatures/{i}");
        if required.contains(name) {
            report.push(Issue::error(
                "SEM-022",
                &at,
                "Feature is present in both lists.",
            ));
        }
        if features::required_only(name) {
            report.push(Issue::error(
                "SEM-022",
                &at,
                "This feature has no optional fallback.",
            ));
        }
    }
    for list in ["requiredFeatures", "optionalFeatures"] {
        for (i, value) in array(&root[list]).iter().enumerate() {
            let name = value.as_str().expect("schema feature");
            let at = format!("/{list}/{i}");
            if features::known(name) {
                report.push(Issue::warning(
                    "SEM-022",
                    &at,
                    format!("Feature {name} applies to project content, not a shotlist."),
                ));
            }
        }
    }
    // Feature refusals follow semantic validation, never hide malformed content.
    if !report.valid {
        return;
    }
    for (i, value) in array(&root["requiredFeatures"]).iter().enumerate() {
        report.push(Issue::refusal(
            "RDR-001",
            &format!("/requiredFeatures/{i}"),
            format!(
                "Required feature {} is not supported by shotlist-meta-1.",
                value.as_str().expect("schema feature")
            ),
        ));
    }
    for (i, value) in array(&root["optionalFeatures"]).iter().enumerate() {
        let name = value.as_str().expect("schema feature");
        report.push(Issue::warning(
            if features::known(name) {
                "RDR-002"
            } else {
                "RDR-003"
            },
            &format!("/optionalFeatures/{i}"),
            format!("Optional feature {name} is ignored by the metadata guide."),
        ));
    }
}
