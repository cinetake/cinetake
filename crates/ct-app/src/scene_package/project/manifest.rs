//! Admission of Scene Package 1.x project manifests under `project-cut-1`.
//!
//! The decision is the one of the format's reference validator run with this
//! profile: the same accept set, and the same codes for what it rejects. Media are
//! not decoded here, and their media-level checks are reported as not performed.

use crate::scene_package::reader::{
    Dialect, json,
    report::{Issue, Report},
    schema,
    semantic::calendar,
};

mod convert;
mod model;
mod profile;
mod semantic;
mod shapes;
#[cfg(test)]
mod tests;

/// This reader reports with the reference validator's codes; see `Dialect`.
const DIALECT: Dialect = Dialect::Reference;

pub use model::*;
pub(super) use profile::NAME as PROFILE;

/// Decides whether `bytes` are a manifest this reader admits. The report of a
/// refusal tells an invalid package (`valid` is false) from a valid one the reader
/// refuses (`valid` is true, `accepted` is false).
pub fn validate(bytes: &[u8]) -> Result<Manifest, Report> {
    decide(bytes, true)
}

/// The model of a valid project manifest the profile was not asked about: for the
/// tests that what the profile refuses, the stages after it refuse as well. Only a
/// manifest that is inside the profile in every other respect can be converted.
#[cfg(test)]
pub(in crate::scene_package::project) fn without_profile(bytes: &[u8]) -> Result<Manifest, Report> {
    decide(bytes, false)
}

fn decide(bytes: &[u8], profiled: bool) -> Result<Manifest, Report> {
    let parsed = json::parse(bytes).map_err(Report::blocked)?;
    let raw = &parsed.value;
    if !raw.is_object() || raw["format"].as_str() != Some("scene-package") {
        return Err(Report::blocked(Issue::error(
            "SCH-003",
            "/format",
            "Not a Scene Package manifest.",
        )));
    }
    let version = raw["version"].as_str().and_then(version);
    if version.is_some_and(|(major, _)| major != "1") {
        return Err(Report::blocked(Issue::error(
            "VER-001",
            "/version",
            "Unsupported Scene Package major version.",
        )));
    }
    // A minor above 0 in the schema's own spelling: 1 to 9999 without leading zero.
    let newer = version.is_some_and(|(_, minor)| {
        minor.len() <= 4 && !minor.starts_with('0') && minor.parse::<u32>().is_ok()
    });
    let project = raw["kind"].as_str() == Some("project");
    let mut report = Report::accepted();
    let root = if project {
        shapes::root
    } else {
        schema::fields::common
    };
    schema::validate(&parsed, newer, root, DIALECT, &mut report);
    if !report.valid {
        return Err(report);
    }
    if newer {
        report.push(Issue::warning(
            "VER-002",
            "/version",
            "Newer minor version: unknown members are ignored.",
        ));
    }
    if !project {
        calendar(raw, &mut report);
        if !report.valid {
            return Err(report);
        }
        // This is a refusal, not a claim that a different kind passed its rules.
        report.valid = false;
        report.push(Issue::refusal(
            "PRF-001",
            "/kind",
            format!("{} accepts only project packages.", profile::NAME),
        ));
        report.not_performed.push(format!(
            "Kind-specific schema and semantic checks for {}.",
            raw["kind"].as_str().expect("schema kind")
        ));
        return Err(report);
    }
    let used = semantic::validate(raw, &mut report);
    // Like the reference, the reader's and the profile's decisions are reported
    // beside semantic errors. Nothing is read from the archive in either case.
    let approximations = profile::reader(raw, &used, &mut report);
    if profiled {
        profile::check(raw, &mut report);
    }
    if !report.accepted {
        return Err(report);
    }
    report.push(Issue::info(
        "PRF-010",
        "/media",
        format!("Media-level checks are not performed by {}.", profile::NAME),
    ));
    report
        .not_performed
        .push("MED-001 through MED-013; media decoding and interpretation.".into());
    Ok(convert::convert(parsed.value, approximations, report))
}

/// `major.minor` in decimal digits, as the reference reads a version before the
/// schema judges its spelling.
fn version(text: &str) -> Option<(&str, &str)> {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    text.split_once('.')
        .filter(|(major, minor)| digits(major) && digits(minor))
}
