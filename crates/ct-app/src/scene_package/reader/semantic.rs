//! Semantic rules of the members every kind shares. No path is opened and no
//! media is decoded.

use super::report::{Issue, Report};
use super::{Dialect, MAX_SAFE, json::child, schema::CANVAS_RATES};
use serde_json::Value;
use std::collections::BTreeMap;

mod inventory;
mod provenance;

pub const FLICKS_PER_SECOND: u64 = 705_600_000;
/// 24 hours in flicks (spec 7.1).
pub const DAY: u64 = 86_400 * FLICKS_PER_SECOND;

/// Inventory, references into it, and the limits and provenance of every medium
/// (SEM-002, SEM-003, SEM-020, SEM-024 to SEM-026). Returns the media by id; of
/// two media with one id the later one answers, and the caller reports SEM-001.
pub fn media<'a>(
    root: &'a Value,
    dialect: Dialect,
    report: &mut Report,
) -> BTreeMap<&'a str, &'a Value> {
    inventory::validate(root, dialect, report);
    let mut media = BTreeMap::new();
    for (i, item) in array(&root["media"]).iter().enumerate() {
        let at = format!("/media/{i}");
        media.insert(string(item, "id"), item);
        media_limits(item, &at, dialect, report);
        provenance::validate(item, &at, dialect, report);
    }
    media
}

/// The canvas rates as a schema violation of their own, for a reader whose schema
/// stage takes them as ranges (`schema::fields::canvas`).
pub fn canvas_rates(canvas: &Value, report: &mut Report) {
    let num = uint(&canvas["frameRate"], "num");
    let den = uint(&canvas["frameRate"], "den");
    if !CANVAS_RATES.contains(&(num, den)) {
        report.push(Issue::error(
            "SCH-001",
            "/canvas/frameRate",
            "Canvas frame rate is not one of the eight permitted rates.",
        ));
    }
    if ![44100, 48000].contains(&uint(canvas, "sampleRate")) {
        report.push(Issue::error(
            "SCH-001",
            "/canvas/sampleRate",
            "Canvas sample rate must be 44100 or 48000.",
        ));
    }
}

fn media_limits(item: &Value, at: &str, dialect: Dialect, report: &mut Report) {
    let kind = string(item, "kind");
    if matches!(kind, "video" | "image" | "imageSequence")
        && let (Some(width), Some(height)) = (item["width"].as_u64(), item["height"].as_u64())
        && width * height > 40_000_000
    {
        report.push(Issue::error("SEM-025", at, "Medium exceeds 40 megapixels."));
    }
    if matches!(kind, "video" | "imageSequence") {
        let rate = &item["frameRate"];
        let num = uint(rate, "num");
        let den = uint(rate, "den");
        if gcd(num, den) != 1 {
            report.push(Issue::error(
                "SEM-026",
                &child(at, "frameRate"),
                "Frame rate is not a reduced fraction.",
            ));
        }
        if num > 120 * den {
            report.push(Issue::error(
                "SEM-025",
                &child(at, "frameRate"),
                "Medium exceeds 120 frames per second.",
            ));
        }
        if kind == "imageSequence" && frame_duration(num, den).is_none() {
            report.push(Issue::error(
                "SEM-026",
                &child(at, "frameRate"),
                "Sequence frame duration must be a whole number of flicks.",
            ));
        }
    }
    if duration(item, dialect).is_some_and(|d| d > u128::from(DAY)) {
        report.push(Issue::error("SEM-025", at, "Medium exceeds 24 hours."));
    }
}

pub fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// The duration of one frame in flicks, where it is a whole number of them.
pub fn frame_duration(num: u64, den: u64) -> Option<u64> {
    (FLICKS_PER_SECOND * den)
        .is_multiple_of(num)
        .then(|| FLICKS_PER_SECOND * den / num)
}

/// The duration of a time-based medium in flicks; `None` for stills and fonts.
pub fn duration(item: &Value, dialect: Dialect) -> Option<u128> {
    match string(item, "kind") {
        "video" | "audio" => item["duration"].as_u64().map(u128::from),
        "imageSequence" => {
            let rate = &item["frameRate"];
            let (num, den) = (uint(rate, "num"), uint(rate, "den"));
            let frames = array(&item["frames"]).len() as u128;
            match dialect {
                // Rounded down and capped just above the Time range.
                Dialect::ShotlistMeta1 => Some(
                    (frames * u128::from(FLICKS_PER_SECOND) * u128::from(den) / u128::from(num))
                        .min(u128::from(MAX_SAFE) + 1),
                ),
                // A sequence without a whole frame duration has no duration to
                // compare; SEM-026 already reports it.
                Dialect::Reference => {
                    frame_duration(num, den).map(|frame| u128::from(frame) * frames)
                }
            }
        }
        _ => None,
    }
}

pub fn array(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}
pub fn string<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().expect("validated string")
}
pub fn uint(value: &Value, key: &str) -> u64 {
    value[key].as_u64().expect("validated unsigned integer")
}

/// SEM-031: `createdAt` names an existing calendar day, time and offset.
pub fn calendar(root: &Value, report: &mut Report) {
    let value = root["createdAt"].as_str().expect("schema date");
    let n =
        |range: std::ops::Range<usize>| value[range].parse::<u32>().expect("schema decimal date");
    let year = n(0..4);
    let month = n(5..7);
    let day = n(8..10);
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 0,
    };
    let offset_valid = value.ends_with('Z') || {
        let last = value.len();
        n(last - 5..last - 3) <= 23 && n(last - 2..last) <= 59
    };
    if day == 0 || day > days || n(11..13) > 23 || n(14..16) > 59 || n(17..19) > 59 || !offset_valid
    {
        report.push(Issue::error(
            "SEM-031",
            "/createdAt",
            "Date-time is not calendar-valid.",
        ));
    }
}
