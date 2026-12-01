use super::{Dialect, Issue, Report, array, string};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn validate(root: &Value, dialect: Dialect, report: &mut Report) {
    let mut inventory = BTreeSet::new();
    let mut nodes: BTreeMap<String, (String, bool)> =
        BTreeMap::from([("manifest.json".into(), ("manifest.json".into(), true))]);
    for (i, file) in array(&root["files"]).iter().enumerate() {
        let path = string(file, "path");
        let at = format!("/files/{i}/path");
        if !inventory.insert(path) {
            report.push(Issue::error("SEM-002", &at, "Duplicate inventory path."));
        }
        let parts: Vec<_> = path.split('/').collect();
        for (index, part) in parts.iter().enumerate() {
            if reserved(part) {
                report.push(Issue::error(
                    "SEM-002",
                    &at,
                    "Reserved Windows device name in path.",
                ));
            }
            let prefix = parts[..=index].join("/");
            let is_file = index + 1 == parts.len();
            if let Some((spelling, was_file)) = nodes.get(&prefix.to_ascii_lowercase()) {
                if spelling != &prefix || *was_file != is_file || is_file {
                    report.push(Issue::error(
                        "SEM-002",
                        &at,
                        "Path spelling, file, or directory collision.",
                    ));
                }
            } else {
                nodes.insert(prefix.to_ascii_lowercase(), (prefix, is_file));
            }
        }
    }
    let mut referenced = BTreeSet::new();
    let mut content = BTreeSet::new();
    for (i, medium) in array(&root["media"]).iter().enumerate() {
        let mut paths = Vec::new();
        let kind = string(medium, "kind");
        if kind != "imageSequence"
            && let Some(path) = medium["path"].as_str()
        {
            paths.push((path, false, format!("/media/{i}/path")));
        }
        for (j, frame) in (if kind == "imageSequence" {
            array(&medium["frames"])
        } else {
            &[]
        })
        .iter()
        .enumerate()
        {
            paths.push((
                frame.as_str().expect("schema path"),
                false,
                format!("/media/{i}/frames/{j}"),
            ));
        }
        if kind == "font"
            && let Some(path) = medium["licensePath"].as_str()
        {
            paths.push((path, true, format!("/media/{i}/licensePath")));
        }
        if let Some(path) = medium["rights"]["licensePath"].as_str() {
            paths.push((path, true, format!("/media/{i}/rights/licensePath")));
        }
        for (path, license, at) in paths {
            // The rule index scopes SEM-002 to `files`: a named path listed there is
            // reported there, and one that is not listed is SEM-003.
            if dialect == Dialect::ShotlistMeta1 && path.split('/').any(reserved) {
                report.push(Issue::error(
                    "SEM-002",
                    &at,
                    "Reserved Windows device name in reference path.",
                ));
            }
            if !inventory.contains(path) {
                report.push(Issue::error(
                    "SEM-003",
                    &at,
                    "Referenced file is absent from the inventory.",
                ));
            }
            referenced.insert(path);
            // A content file is named as content exactly once (spec 8.1): by one
            // medium, and by an image sequence for one frame only.
            if !license && !content.insert(path) {
                report.push(Issue::error(
                    "SEM-003",
                    &at,
                    "File is named as the content of a medium more than once.",
                ));
            }
        }
    }
    for (i, file) in array(&root["files"]).iter().enumerate() {
        if !referenced.contains(string(file, "path")) {
            report.push(Issue::error(
                "SEM-003",
                &format!("/files/{i}"),
                "Inventory file has no media or license reference.",
            ));
        }
    }
}

fn reserved(segment: &str) -> bool {
    let stem = segment
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && matches!(stem.as_bytes()[3], b'1'..=b'9')
}
