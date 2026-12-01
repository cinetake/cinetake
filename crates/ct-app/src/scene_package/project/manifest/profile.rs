//! What `project-cut-1` accepts of a valid project package, and the reader's
//! feature decisions (spec 3.2 and 12.3, format repository `docs/a1-acceptance.md`).
//!
//! What the profile cannot show exactly is refused with its reason (PRF-002), never
//! dropped. Data the reader validates and does not keep is a warning (PRF-011).

use super::Approximation;
use crate::scene_package::reader::{
    features,
    report::{Issue, Report},
    semantic::{array, string, uint},
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub(in crate::scene_package::project) const NAME: &str = "project-cut-1";

/// The shortest item the profile accepts: the shortest clip of the editor.
const FLICKS_PER_MS: u128 = 705_600;

/// The reader of this profile supports no feature of version 1.0. A required one
/// refuses the package (RDR-001); an optional one the content uses falls back as
/// Appendix B defines (RDR-002); an unknown optional one is reported (RDR-003).
pub(super) fn reader(
    root: &Value,
    used: &BTreeSet<&'static str>,
    report: &mut Report,
) -> Vec<Approximation> {
    let declared = |list| {
        array(&root[list])
            .iter()
            .map(|feature| feature.as_str().expect("schema feature"))
            .enumerate()
    };
    for (i, feature) in declared("requiredFeatures") {
        report.push(
            Issue::refusal(
                "RDR-001",
                &format!("/requiredFeatures/{i}"),
                format!("Required feature {feature} is not supported by {NAME}."),
            )
            .with([feature]),
        );
    }
    let mut approximations = Vec::new();
    for (i, feature) in declared("optionalFeatures") {
        let at = format!("/optionalFeatures/{i}");
        let fallback = if !features::known(feature) {
            report.push(
                Issue::warning(
                    "RDR-003",
                    &at,
                    format!("Optional feature {feature} is unknown; its values fall back."),
                )
                .with([feature]),
            );
            None
        } else if used.contains(feature) {
            let fallback = features::fallback(feature);
            report.push(
                Issue::warning(
                    "RDR-002",
                    &at,
                    format!(
                        "Optional feature {feature} is approximated: {}.",
                        fallback.unwrap_or("no fallback is defined")
                    ),
                )
                .with([feature]),
            );
            fallback
        } else {
            continue;
        };
        approximations.push(Approximation {
            feature: feature.to_owned(),
            fallback,
        });
    }
    approximations
}

pub(super) fn check(root: &Value, report: &mut Report) {
    let mut refuse = |at: &str, message: &str| {
        report.push(Issue::refusal("PRF-002", at, format!("{NAME}: {message}")));
    };
    let mut ignored = Vec::new();
    let timeline = &root["timeline"];
    let canvas = &root["canvas"];
    if uint(canvas, "sampleRate") != 48000 {
        refuse("/canvas/sampleRate", "renders at 48 kHz only");
    }
    let mut media = BTreeMap::new();
    for (i, medium) in array(&root["media"]).iter().enumerate() {
        media.insert(string(medium, "id"), medium);
        match string(medium, "kind") {
            "video" | "audio" => {}
            "font" => ignored.push((
                format!("/media/{i}"),
                "a font is ignored; the reader's default font is used".to_owned(),
            )),
            _ => refuse(&format!("/media/{i}"), "accepts video and audio media only"),
        }
    }
    if timeline.get("renderMediaId").is_some() {
        refuse("/timeline/renderMediaId", "accepts no finished render");
    }
    if !array(&timeline["markers"]).is_empty() {
        refuse(
            "/timeline/markers",
            "keeps chapters only; markers are refused, not dropped",
        );
    }
    if !array(&root["transcripts"]).is_empty() {
        refuse("/transcripts", "refuses source transcripts");
    }
    let tracks = array(&timeline["tracks"]);
    let video = |track: &&Value| string(track, "kind") == "video";
    if tracks.iter().filter(video).count() != 1 {
        refuse("/timeline/tracks", "accepts exactly one (base) video track");
    }
    // Where the last item of any track ends.
    let mut last = 0u128;
    for (i, track) in tracks.iter().enumerate() {
        for (j, item) in array(&track["items"]).iter().enumerate() {
            let at = format!("/timeline/tracks/{i}/items/{j}");
            let medium = media.get(string(item, "mediaId"));
            if !video(&track) {
                if medium.is_some_and(|medium| string(medium, "kind") != "audio") {
                    refuse(
                        &format!("{at}/mediaId"),
                        "accepts sound from audio media only",
                    );
                }
                continue;
            }
            // A clip of another size or rate would need a fit or a conversion the
            // first reader does not compute.
            let fits = |medium: &&Value| {
                string(medium, "kind") == "video"
                    && medium["width"] == canvas["width"]
                    && medium["height"] == canvas["height"]
                    && medium["frameRate"]["num"] == canvas["frameRate"]["num"]
                    && medium["frameRate"]["den"] == canvas["frameRate"]["den"]
            };
            if medium.is_some_and(|medium| !fits(medium)) {
                refuse(
                    &format!("{at}/mediaId"),
                    "accepts picture items that are videos of the canvas's size and frame rate",
                );
            }
            for member in ["sourceRect", "opacity", "playback"] {
                if item.get(member).is_some() {
                    refuse(
                        &format!("{at}/{member}"),
                        "accepts no such member on a picture item",
                    );
                }
            }
        }
        // Only a video track has transitions. On an audio track the member is
        // unknown, and a newer minor version's unknown members are ignored.
        let transitions = if video(&track) {
            array(&track["transitions"])
        } else {
            &[]
        };
        // Per item id, the halves of its fades through black, summed. The other
        // types fall back to cuts and take no time from a clip.
        let mut fades = BTreeMap::<&str, u128>::new();
        for (j, transition) in transitions.iter().enumerate() {
            if string(transition, "type") != "fadeThroughBlack" {
                continue;
            }
            if transition["outDuration"] != transition["inDuration"] {
                refuse(
                    &format!("/timeline/tracks/{i}/transitions/{j}"),
                    "accepts fadeThroughBlack with equal halves only",
                );
                continue;
            }
            let half = u128::from(uint(transition, "outDuration"));
            for end in ["fromItem", "toItem"] {
                *fades.entry(string(transition, end)).or_default() += half;
            }
        }
        // The reader's fade through black is one transition centred on the cut,
        // twice as long as each half and counted whole on both clips: doubled, the
        // fades of a clip fit into it. Its shortest clip is 1 ms.
        for (j, item) in array(&track["items"]).iter().enumerate() {
            let at = format!("/timeline/tracks/{i}/items/{j}");
            let duration = u128::from(uint(item, "duration"));
            let faded = fades.get(string(item, "id")).copied().unwrap_or(0);
            if 2 * faded > duration {
                refuse(
                    &at,
                    "needs twice the fades through black of a clip to fit into the clip",
                );
            }
            if duration < FLICKS_PER_MS {
                refuse(&format!("{at}/duration"), "accepts items of at least 1 ms");
            }
            last = last.max(u128::from(uint(item, "start")) + duration);
        }
    }
    // The reader's timeline ends with its last item.
    let stated = u128::from(uint(timeline, "duration"));
    if stated > last {
        ignored.push((
            "/timeline/duration".to_owned(),
            format!(
                "the time after the last item ({} flicks) is not kept",
                stated - last
            ),
        ));
    }
    // One language: choosing among several is the fallback of multiLanguage, which
    // this reader would have to apply without being able to show the rest.
    let caption_tracks = array(&timeline["captionTracks"]);
    if caption_tracks.len() > 1 {
        refuse(
            "/timeline/captionTracks",
            "accepts at most one caption track",
        );
    }
    let languages: BTreeSet<_> = tracks
        .iter()
        .filter(|track| !video(track))
        .filter_map(|track| track["language"].as_str())
        .collect();
    if languages.len() > 1 {
        refuse("/timeline/tracks", "accepts audio tracks of one language");
    }
    for (i, track) in caption_tracks.iter().enumerate() {
        let at = format!("/timeline/captionTracks/{i}");
        if track["style"]["maxWidthFraction"].as_f64() != Some(0.9) {
            refuse(
                &format!("{at}/style/maxWidthFraction"),
                "accepts a caption width of 0.9 only",
            );
        }
        let with_words = array(&track["cues"])
            .iter()
            .filter(|cue| cue.get("words").is_some())
            .count();
        if with_words != 0 {
            ignored.push((
                at,
                format!("words of {with_words} cue(s) are validated and not kept"),
            ));
        }
    }
    for member in ["scenes", "shots"] {
        if !array(&timeline[member]).is_empty() {
            ignored.push((
                format!("/timeline/{member}"),
                format!("{member} are not kept"),
            ));
        }
    }
    for (at, message) in ignored {
        report.push(Issue::warning("PRF-011", &at, format!("{NAME}: {message}")));
    }
}
