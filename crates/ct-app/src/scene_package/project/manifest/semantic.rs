//! The semantic rules of a project package (spec 6 to 12, SEM-001 to SEM-033) with
//! the conditions and codes of the format's reference validator. No path is opened
//! and no media is decoded.
//!
//! Every rule runs even after another one failed: a package with several faults is
//! reported with all of them, as the reference does.

use super::DIALECT;
use crate::scene_package::reader::{
    MAX_SAFE, features,
    json::child,
    report::{Issue, Report},
    semantic::{
        DAY, FLICKS_PER_SECOND, array, calendar, duration as media_duration, frame_duration,
        media as declared_media, string, uint,
    },
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

mod captions;
mod items;
mod transitions;

/// Package times are flicks up to 2^53 - 1. Sums and the products with a speed of
/// at most 1,000,000 stay far inside 128 bits (SEM-007).
type Flicks = i128;

fn time(value: &Value, key: &str) -> Flicks {
    Flicks::from(uint(value, key))
}
fn optional_time(value: &Value, key: &str) -> Option<Flicks> {
    value.get(key).map(|_| time(value, key))
}

/// The items seen so far by id, with the index of their track. Of two items with
/// one id the later one answers; SEM-001 reports the pair.
type Items<'a> = BTreeMap<&'a str, (usize, &'a Value)>;

struct Rules<'a, 'r> {
    root: &'a Value,
    report: &'r mut Report,
    ids: BTreeMap<&'static str, BTreeSet<&'a str>>,
    media: BTreeMap<&'a str, &'a Value>,
    referenced: BTreeSet<&'a str>,
    used: BTreeSet<&'static str>,
    /// Speeds other than 1 that `playback.speedMicro` covers, and those it does not.
    micro_speed: bool,
    general_speed: bool,
    /// Whether the package declares a feature version 1.0 does not know. Only then
    /// can an unknown value of an extensible field be attributed to one (spec 12.4).
    unknown_feature: bool,
}

/// Runs every semantic rule and returns the features the content uses.
pub(super) fn validate(root: &Value, report: &mut Report) -> BTreeSet<&'static str> {
    calendar(root, report);
    let media = declared_media(root, DIALECT, report);
    let declared = |list| {
        array(&root[list])
            .iter()
            .map(|f| f.as_str().expect("feature"))
    };
    let mut rules = Rules {
        root,
        report,
        ids: BTreeMap::new(),
        media,
        referenced: BTreeSet::new(),
        used: BTreeSet::new(),
        micro_speed: false,
        general_speed: false,
        unknown_feature: declared("requiredFeatures")
            .chain(declared("optionalFeatures"))
            .any(|feature| !features::known(feature)),
    };
    for (i, medium) in array(&root["media"]).iter().enumerate() {
        rules.id("media", string(medium, "id"), &format!("/media/{i}"));
    }
    rules.timeline();
    if let Some(render) = root["timeline"]["renderMediaId"].as_str() {
        rules.referenced.insert(render);
    }
    for (i, medium) in array(&root["media"]).iter().enumerate() {
        if !rules.referenced.contains(string(medium, "id")) {
            rules.warn(
                "SEM-033",
                &format!("/media/{i}"),
                "Medium is not referenced.",
            );
        }
    }
    rules.features();
    rules.disclosure();
    rules.used
}

impl<'a> Rules<'a, '_> {
    fn fail(&mut self, code: &str, at: &str, message: &str) {
        self.report.push(Issue::error(code, at, message));
    }
    fn warn(&mut self, code: &str, at: &str, message: &str) {
        self.report.push(Issue::warning(code, at, message));
    }
    /// SEM-001: an id is unique within its namespace.
    fn id(&mut self, namespace: &'static str, id: &'a str, at: &str) {
        if !self.ids.entry(namespace).or_default().insert(id) {
            self.fail("SEM-001", at, "Duplicate identifier in this namespace.");
        }
    }
    /// Resolves a media reference (SEM-004) of one of the allowed kinds (SEM-005).
    /// A medium of the wrong kind still counts as referenced.
    fn medium(&mut self, id: &'a str, at: &str, allowed: &[&str]) -> Option<&'a Value> {
        let Some(&medium) = self.media.get(id) else {
            self.fail("SEM-004", at, "Reference to an absent medium.");
            return None;
        };
        self.referenced.insert(id);
        if !allowed.contains(&string(medium, "kind")) {
            self.fail("SEM-005", at, "Reference to a medium of the wrong kind.");
            return None;
        }
        Some(medium)
    }
    /// SEM-024: an unknown value of a feature-gated extensible field.
    fn extensible(&mut self, at: &str, message: &str) {
        if self.unknown_feature {
            self.warn("SEM-024", at, message);
        } else {
            self.fail("SEM-024", at, message);
        }
    }

    fn timeline(&mut self) {
        let root = self.root;
        let timeline = &root["timeline"];
        let canvas = &root["canvas"];
        let total = time(timeline, "duration");
        let rate = &canvas["frameRate"];
        let frame = Flicks::from(
            frame_duration(uint(rate, "num"), uint(rate, "den")).expect("schema canvas rate"),
        );
        let sample = Flicks::from(FLICKS_PER_SECOND / uint(canvas, "sampleRate"));
        if total > Flicks::from(DAY) {
            self.fail(
                "SEM-007",
                "/timeline/duration",
                "Timeline exceeds 24 hours.",
            );
        }
        let listed = |name| {
            timeline.get(name).map(|list| {
                array(list)
                    .iter()
                    .map(|entry| string(entry, "id"))
                    .collect()
            })
        };
        let scenes: Option<BTreeSet<&str>> = listed("scenes");
        let shots: Option<BTreeSet<&str>> = listed("shots");
        let mut audio_languages = BTreeSet::new();
        let (mut base_seen, mut video_seen) = (false, false);
        let mut items = Items::new();
        for (index, track) in array(&timeline["tracks"]).iter().enumerate() {
            let at = format!("/timeline/tracks/{index}");
            self.id("tracks", string(track, "id"), &at);
            let video = string(track, "kind") == "video";
            if video {
                if string(track, "role") == "base" {
                    if base_seen {
                        self.fail("SEM-013", &at, "Only one base track is allowed.");
                    }
                    if video_seen {
                        self.fail("SEM-013", &at, "The base track is the first video track.");
                    }
                    base_seen = true;
                } else {
                    self.used.insert("overlays");
                }
                video_seen = true;
            } else if let Some(language) = track["language"].as_str() {
                audio_languages.insert(language);
            }
            let (mut previous_end, mut previous_start) = (0, -1);
            for (i, item) in array(&track["items"]).iter().enumerate() {
                let at = format!("{at}/items/{i}");
                self.id("items", string(item, "id"), &at);
                items.insert(string(item, "id"), (index, item));
                let start = time(item, "start");
                let end = start + time(item, "duration");
                if start <= previous_start {
                    self.fail("SEM-006", &at, "Items are not sorted by start.");
                }
                if start < previous_end {
                    self.fail("SEM-006", &at, "Items of one track overlap.");
                }
                if end > total {
                    self.fail("SEM-007", &at, "Item ends after the timeline.");
                }
                if end > Flicks::from(MAX_SAFE) {
                    self.fail("SEM-007", &at, "Item end exceeds the Time range.");
                }
                (previous_end, previous_start) = (end, start);
                for (member, known) in [("sceneId", &scenes), ("shotId", &shots)] {
                    if let (Some(known), Some(id)) = (known, item[member].as_str())
                        && !known.contains(id)
                    {
                        self.warn(
                            "SEM-018",
                            &child(&at, member),
                            "Reference is not in the timeline.",
                        );
                    }
                }
                if video {
                    self.visual_item(item, &at, frame);
                } else {
                    self.audio_item(item, &at, sample);
                }
            }
            if video {
                self.transitions(track, index, &at, &items, frame);
            }
        }
        if !base_seen {
            self.fail(
                "SEM-013",
                "/timeline/tracks",
                "A project has one base video track.",
            );
        }
        let caption_tracks = array(&timeline["captionTracks"]);
        if audio_languages.len() > 1 || caption_tracks.len() > 1 {
            self.used.insert("multiLanguage");
        }
        let mut languages = BTreeSet::new();
        for (i, track) in caption_tracks.iter().enumerate() {
            let at = format!("/timeline/captionTracks/{i}");
            self.id("captionTracks", string(track, "id"), &at);
            if !languages.insert(string(track, "language")) {
                self.fail("SEM-016", &at, "Two caption tracks share a language.");
            }
            self.cues(array(&track["cues"]), total, &child(&at, "cues"), false);
            self.caption_style(track, &at);
        }
        self.chapters(array(&timeline["chapters"]), total);
        for (i, marker) in array(&timeline["markers"]).iter().enumerate() {
            let at = format!("/timeline/markers/{i}");
            self.id("markers", string(marker, "id"), &at);
            if time(marker, "time") > total {
                self.fail("SEM-017", &at, "Marker lies after the timeline.");
            }
        }
        let mut previous_end = 0;
        for (i, scene) in array(&timeline["scenes"]).iter().enumerate() {
            let at = format!("/timeline/scenes/{i}");
            self.id("scenes", string(scene, "id"), &at);
            let end = time(scene, "start") + time(scene, "duration");
            if end > total {
                self.fail("SEM-018", &at, "Scene ends after the timeline.");
            }
            if time(scene, "start") < previous_end {
                self.warn("SEM-018", &at, "Scenes are unsorted or overlap.");
            }
            previous_end = end;
        }
        for (i, shot) in array(&timeline["shots"]).iter().enumerate() {
            let at = format!("/timeline/shots/{i}");
            self.id("shots", string(shot, "id"), &at);
            if time(shot, "start") + time(shot, "duration") > total {
                self.fail("SEM-018", &at, "Shot ends after the timeline.");
            }
            if let (Some(scenes), Some(scene)) = (&scenes, shot["sceneId"].as_str())
                && !scenes.contains(scene)
            {
                self.fail(
                    "SEM-018",
                    &child(&at, "sceneId"),
                    "Shot names an absent scene.",
                );
            }
        }
        if let Some(id) = timeline["renderMediaId"].as_str()
            && let Some(render) = self.medium(id, "/timeline/renderMediaId", &["video"])
            && (time(render, "duration") - total).abs() > frame
        {
            self.warn(
                "SEM-019",
                "/timeline/renderMediaId",
                "Render and timeline durations differ by more than one frame.",
            );
        }
        if timeline.get("loudness").is_some() {
            self.used.insert("loudness");
        }
        for (i, transcript) in array(&root["transcripts"]).iter().enumerate() {
            self.transcript(transcript, &format!("/transcripts/{i}"));
        }
    }

    /// SEM-022: what the content uses is declared in exactly one list, and only a
    /// feature with a fallback is optional.
    fn features(&mut self) {
        let root = self.root;
        let declared = |list| -> Vec<&'a str> {
            array(&root[list])
                .iter()
                .map(|f| f.as_str().expect("schema feature"))
                .collect()
        };
        let (required, optional) = (declared("requiredFeatures"), declared("optionalFeatures"));
        // `playback.speedMicro` is the narrower feature; `playback.speed` covers it.
        let general = "playback.speed";
        if self.general_speed
            || self.micro_speed && (required.contains(&general) || optional.contains(&general))
        {
            self.used.insert(general);
        } else if self.micro_speed {
            self.used.insert("playback.speedMicro");
        }
        if required.iter().any(|feature| optional.contains(feature)) {
            self.fail("SEM-022", "/optionalFeatures", "Feature is in both lists.");
        }
        for feature in self.used.clone() {
            if !required.contains(&feature) && !optional.contains(&feature) {
                self.fail(
                    "SEM-022",
                    "/requiredFeatures",
                    "A used feature is not declared.",
                );
            }
            if optional.contains(&feature) && features::required_only(feature) {
                self.fail(
                    "SEM-022",
                    "/optionalFeatures",
                    "This feature has no fallback.",
                );
            }
        }
        for (list, names) in [
            ("/requiredFeatures", &required),
            ("/optionalFeatures", &optional),
        ] {
            for (i, feature) in names.iter().enumerate() {
                if features::known(feature) && !self.used.contains(feature) {
                    self.warn(
                        "SEM-022",
                        &format!("{list}/{i}"),
                        "Feature is declared but not used.",
                    );
                }
            }
        }
    }

    /// SEM-032: a reviewed classification names who reviewed it.
    fn disclosure(&mut self) {
        let disclosure = &self.root["disclosure"];
        let reviewed = string(disclosure, "deepfake") != "unreviewed"
            || string(&disclosure["platformFlags"], "youtubeGenAi") != "unreviewed";
        if reviewed && disclosure.get("reviewedBy").is_none() {
            self.warn(
                "SEM-032",
                "/disclosure",
                "A reviewed classification names no reviewer.",
            );
        }
    }
}

/// The length of a time-based medium on its own clock.
fn length(medium: &Value) -> Option<Flicks> {
    media_duration(medium, DIALECT).map(|flicks| Flicks::try_from(flicks).expect("bounded"))
}

/// The playback speed of a visual item as a fraction; 1 where it names none.
fn speed(item: &Value) -> (Flicks, Flicks) {
    match item
        .get("playback")
        .and_then(|playback| playback.get("speed"))
    {
        Some(speed) => (time(speed, "num"), time(speed, "den")),
        None => (1, 1),
    }
}
