//! Metadata-only admission for Scene Package 1.x shotlists (shotlist-meta-1).
//!
//! Other recognized kinds are refused, not certified as valid by this reader.
//! Archive structure and payload integrity are separate ordered admission stages.

use super::report::{Issue, Report};
use crate::scene_package::reader::{self, Dialect, json, schema};
use ct_model::{FrameRate, Time};
use serde_json::Value;

pub(super) use reader::InventoryFile;

mod semantic;
mod shapes;
#[cfg(test)]
mod tests;

/// The reports of this reader predate the reference validator; see `Dialect`.
const DIALECT: Dialect = Dialect::ShotlistMeta1;

#[derive(Clone, Debug)]
pub(super) struct Manifest {
    pub package_id: String,
    pub project_ref: String,
    pub revision: String,
    pub language: Option<String>,
    pub canvas: Canvas,
    pub scenes: Vec<Scene>,
    pub shots: Vec<Shot>,
    pub files: Vec<InventoryFile>,
    pub ignored_media: usize,
    pub raw: Value,
    pub report: Report,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Canvas {
    pub width: u32,
    pub height: u32,
    pub frame_rate: FrameRate,
    pub sample_rate: u32,
}
#[derive(Clone, Debug)]
pub(super) struct Scene {
    pub id: String,
    pub title: Option<String>,
}
#[derive(Clone, Debug)]
pub(super) struct Shot {
    pub id: String,
    pub revision: String,
    pub title: String,
    pub instruction: String,
    pub scene_id: Option<String>,
    pub order: u64,
    pub target_duration: Option<Time>,
    pub narration_text: Option<String>,
    pub reference_media_id: Option<String>,
}
pub(super) fn validate(bytes: &[u8]) -> Result<Manifest, Report> {
    let parsed = json::parse(bytes).map_err(Report::blocked)?;
    let raw = &parsed.value;
    if !raw.is_object() || raw["format"].as_str() != Some("scene-package") {
        return Err(Report::blocked(Issue::error(
            "SCH-003",
            "",
            "Not a Scene Package manifest.",
        )));
    }
    let mut report = Report::accepted();
    if let Some(version) = raw["version"].as_str()
        && let Some((major, _)) = version.split_once('.')
        && !major.is_empty()
        && major.bytes().all(|b| b.is_ascii_digit())
        && (major == "0" || !major.starts_with('0'))
        && major != "1"
    {
        return Err(Report::blocked(Issue::error(
            "VER-001",
            "/version",
            "Unsupported Scene Package major version.",
        )));
    }
    let newer = raw["version"]
        .as_str()
        .and_then(|v| v.strip_prefix("1."))
        .and_then(|v| v.parse::<u32>().ok())
        .is_some_and(|minor| minor > 0);
    if newer {
        report.push(Issue::warning(
            "VER-002",
            "/version",
            "Newer minor version: unknown members are ignored.",
        ));
    }
    let shotlist = raw["kind"].as_str() == Some("shotlist");
    let root = if shotlist {
        shapes::root
    } else {
        schema::fields::common
    };
    schema::validate(&parsed, newer, root, DIALECT, &mut report);
    if !report.valid {
        return Err(report);
    }
    reader::semantic::calendar(raw, &mut report);
    if !report.valid {
        return Err(report);
    }
    if !shotlist {
        // This is a refusal, not a claim that a different kind passed its rules.
        report.valid = false;
        report.push(Issue::refusal(
            "PRF-001",
            "/kind",
            "shotlist-meta-1 accepts only shotlist packages.",
        ));
        report.not_performed.push(format!(
            "Kind-specific schema and semantic checks for {}.",
            raw["kind"].as_str().expect("schema kind")
        ));
        return Err(report);
    }
    semantic::validate(raw, &mut report);
    semantic::features(raw, &mut report);
    if !report.accepted {
        return Err(report);
    }
    report.push(Issue::info(
        "PRF-010",
        "/media",
        "Media-level checks are not performed by shotlist-meta-1.",
    ));
    report
        .not_performed
        .push("MED-001 through MED-013; media decoding and interpretation.".into());
    let ignored_media = reader::semantic::array(&raw["media"]).len();
    if ignored_media != 0 {
        report.push(Issue::warning(
            "PRF-011",
            "/media",
            "Reference media are retained as metadata only; no still is decoded or shown.",
        ));
    }
    Ok(convert(parsed.value, report))
}

fn convert(raw: Value, report: Report) -> Manifest {
    use reader::semantic::{array, string, uint};
    let owned = |value: &Value, key: &str| string(value, key).to_owned();
    let optional = |value: &Value, key: &str| value[key].as_str().map(str::to_owned);
    let canvas = &raw["canvas"];
    let result_canvas = Canvas {
        width: uint(canvas, "width") as u32,
        height: uint(canvas, "height") as u32,
        frame_rate: FrameRate::new(
            uint(&canvas["frameRate"], "num") as u32,
            uint(&canvas["frameRate"], "den") as u32,
        ),
        sample_rate: uint(canvas, "sampleRate") as u32,
    };
    let scenes = array(&raw["scenes"])
        .iter()
        .map(|value| Scene {
            id: owned(value, "id"),
            title: optional(value, "title"),
        })
        .collect();
    let shots = array(&raw["shots"])
        .iter()
        .map(|value| Shot {
            id: owned(value, "id"),
            revision: owned(value, "revision"),
            title: owned(value, "title"),
            instruction: owned(value, "instruction"),
            scene_id: optional(value, "sceneId"),
            order: uint(value, "order"),
            target_duration: value["targetDuration"]
                .as_u64()
                .map(|ticks| Time::from_ticks(ticks as i64)),
            narration_text: optional(value, "narrationText"),
            reference_media_id: optional(value, "referenceMediaId"),
        })
        .collect();
    let files = reader::inventory(&raw);
    Manifest {
        package_id: owned(&raw, "id"),
        project_ref: owned(&raw["origin"], "projectRef"),
        revision: owned(&raw["origin"], "revision"),
        language: optional(&raw, "language"),
        canvas: result_canvas,
        scenes,
        shots,
        files,
        ignored_media: array(&raw["media"]).len(),
        raw,
        report,
    }
}
