//! What a reader of `project-cut-1` creates from a manifest it admitted, and the
//! marking an export of that unedited import owes (format repository
//! `docs/a1-acceptance.md`, rules A1-R5 and A1-R6).
//!
//! Plain data in package units (flicks, decibels), independent of the editor
//! document. `plan` serializes to the JSON of the format's reference import
//! (`tools/lib/a1-reference.mjs`), member for member and number for number.
//!
//! Gains stay decibels, as the package states them: a linear value differs in its
//! last bit between runtimes and could not be compared exactly. `linear_gain` is the
//! conversion a consumer of the plan applies.

use super::manifest::{
    CaptionStyle, Manifest, Provenance, ProvenanceStatus, Review, SoundRole, Stream, TransitionKind,
};
use crate::scene_package::reader::semantic::array;
use ct_model::{FrameRate, Time};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeSet;

#[cfg(test)]
mod tests;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub canvas: Canvas,
    pub media: Vec<Medium>,
    /// `hidden` on the base track: the picture track is imported hidden, with its
    /// clips.
    pub picture_hidden: bool,
    /// One silent clip per item of the base track: a video track outputs no sound.
    pub picture: Vec<PictureClip>,
    pub cuts: Vec<Cut>,
    pub sound: Vec<SoundTrack>,
    pub captions: Option<Captions>,
    /// One marker per chapter.
    pub markers: Vec<Marker>,
    /// The import report (spec 12.5) in its fixed order: approximations in the order
    /// of `optionalFeatures`, discarded data, ignored extension namespaces, synthetic
    /// media in media order, unreviewed disclosure values.
    pub report: Vec<Line>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Canvas {
    pub width: u32,
    pub height: u32,
    pub frame_rate: FrameRate,
    pub sample_rate: u32,
    /// Gaps of the base track show black (spec 9.2).
    pub background: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Medium {
    pub id: String,
    pub kind: MediumKind,
    pub path: String,
    pub provenance: Provenance,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MediumKind {
    Video,
    Audio,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PictureClip {
    pub item_id: String,
    pub media_id: String,
    pub start: Time,
    pub duration: Time,
    pub source_in: Time,
}

/// Where one picture clip ends exactly where the next one starts. A gap shows
/// black and is no cut.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Cut {
    pub at: Time,
    pub from: String,
    pub to: String,
    #[serde(flatten)]
    pub kind: CutKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CutKind {
    Cut,
    /// The outgoing picture fades to black over `half` before the cut, the incoming
    /// one from black over `half` after it.
    FadeThroughBlack {
        half: Time,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundTrack {
    pub track_id: String,
    pub role: SoundRole,
    /// The track gain in decibels; 0 where the package names none.
    pub gain_db: f64,
    pub muted: bool,
    pub clips: Vec<SoundClip>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundClip {
    pub item_id: String,
    pub media_id: String,
    pub start: Time,
    pub duration: Time,
    pub source_in: Time,
    /// The item gain in decibels; 0 where the package names none.
    pub gain_db: f64,
    /// Fades are linear in amplitude.
    pub fade_in: Time,
    pub fade_out: Time,
    pub muted: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Captions {
    pub language: String,
    pub style: CaptionStyle,
    pub cues: Vec<Cue>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Cue {
    pub start: Time,
    pub end: Time,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Marker {
    pub time: Time,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Line {
    pub kind: LineKind,
    pub subject: String,
    pub objects: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LineKind {
    Approximation,
    Discarded,
    Ignored,
    Synthetic,
    Unreviewed,
}

/// The technical marking of an export (spec 11.3).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Marking {
    pub synthetic: bool,
    /// The union of the reasons of every counted synthetic source region, sorted.
    pub reasons: Vec<String>,
}

/// Decibels to linear amplitude; -96 dB and below is exact silence (spec 9.8). The
/// last binary digit of the result depends on the platform's `pow`, which is inside
/// the tolerance of spec 9.8 and the reason the plan itself keeps decibels.
pub fn linear_gain(decibels: f64) -> f64 {
    if decibels <= -96.0 {
        0.0
    } else {
        10f64.powf(decibels / 20.0)
    }
}

/// The import of an admitted manifest. Package times are taken unchanged.
pub fn plan(manifest: &Manifest) -> Plan {
    let picture = &manifest.picture;
    let mut cuts = Vec::new();
    for pair in picture.items.windows(2) {
        let (from, to) = (&pair[0], &pair[1]);
        // Admission checked every item end against the Time range (SEM-007).
        if from.start.ticks() + from.duration.ticks() != to.start.ticks() {
            continue;
        }
        // The last transition of a pair answers, as in the reference; admission
        // leaves at most one (SEM-014).
        let transition = picture
            .transitions
            .iter()
            .rev()
            .find(|transition| transition.from_item == from.id && transition.to_item == to.id);
        cuts.push(Cut {
            at: to.start,
            from: from.id.clone(),
            to: to.id.clone(),
            kind: match transition.map(|transition| &transition.kind) {
                Some(TransitionKind::FadeThroughBlack { half }) => {
                    CutKind::FadeThroughBlack { half: *half }
                }
                Some(TransitionKind::HardCut { .. }) | None => CutKind::Cut,
            },
        });
    }
    Plan {
        canvas: Canvas {
            width: manifest.canvas.width,
            height: manifest.canvas.height,
            frame_rate: manifest.canvas.frame_rate,
            sample_rate: manifest.canvas.sample_rate,
            background: "#000000",
        },
        media: manifest
            .media
            .iter()
            .map(|medium| Medium {
                id: medium.id.clone(),
                kind: match medium.format {
                    super::manifest::Format::Video { .. } => MediumKind::Video,
                    super::manifest::Format::Audio(_) => MediumKind::Audio,
                },
                path: medium.path.clone(),
                provenance: medium.provenance.clone(),
            })
            .collect(),
        picture_hidden: picture.hidden,
        picture: picture
            .items
            .iter()
            .map(|item| PictureClip {
                item_id: item.id.clone(),
                media_id: item.media_id.clone(),
                start: item.start,
                duration: item.duration,
                source_in: item.source_in,
            })
            .collect(),
        cuts,
        sound: manifest
            .sound
            .iter()
            .map(|track| SoundTrack {
                track_id: track.id.clone(),
                role: track.role,
                gain_db: track.gain_db,
                muted: track.muted,
                clips: track
                    .items
                    .iter()
                    .map(|item| SoundClip {
                        item_id: item.id.clone(),
                        media_id: item.media_id.clone(),
                        start: item.start,
                        duration: item.duration,
                        source_in: item.source_in,
                        gain_db: item.gain_db,
                        fade_in: item.fade_in,
                        fade_out: item.fade_out,
                        muted: item.muted,
                    })
                    .collect(),
            })
            .collect(),
        captions: manifest.captions.as_ref().map(|track| Captions {
            language: track.language.clone(),
            style: track.style.clone(),
            cues: track
                .cues
                .iter()
                .map(|cue| Cue {
                    start: cue.start,
                    end: cue.end,
                    text: cue.text.clone(),
                })
                .collect(),
        }),
        markers: manifest
            .chapters
            .iter()
            .map(|chapter| Marker {
                time: chapter.start,
                label: chapter.title.clone(),
            })
            .collect(),
        report: report(manifest),
    }
}

fn report(manifest: &Manifest) -> Vec<Line> {
    let line = |kind, subject: &str, objects| Line {
        kind,
        subject: subject.to_owned(),
        objects,
    };
    let caption_track: Vec<String> = manifest
        .captions
        .iter()
        .map(|track| track.id.clone())
        .collect();
    // Every transition that is not the core fade becomes a hard cut, whichever
    // transition feature the line is about.
    let cut_instead: Vec<String> = manifest
        .picture
        .transitions
        .iter()
        .filter(|transition| matches!(transition.kind, TransitionKind::HardCut { .. }))
        .map(|transition| transition.id.clone())
        .collect();
    let mut lines = Vec::new();
    for approximation in &manifest.approximations {
        let objects = match approximation.feature.as_str() {
            "transitions.dissolve" | "transitions.motion" | "transitions.clockWipe" => {
                cut_instead.clone()
            }
            "captionStyles.font" | "captionStyles.background" | "captionStyles.wordEmphasis" => {
                caption_track.clone()
            }
            _ => Vec::new(),
        };
        lines.push(line(
            LineKind::Approximation,
            &approximation.feature,
            objects,
        ));
    }
    if manifest
        .captions
        .as_ref()
        .is_some_and(|track| track.cues_with_words != 0)
    {
        lines.push(line(LineKind::Discarded, "words", caption_track));
    }
    for (subject, ids) in [("scenes", &manifest.scenes), ("shots", &manifest.shots)] {
        if !ids.is_empty() {
            lines.push(line(LineKind::Discarded, subject, ids.clone()));
        }
    }
    for namespace in extension_namespaces(&manifest.raw) {
        lines.push(line(
            LineKind::Ignored,
            &format!("extensions.{namespace}"),
            Vec::new(),
        ));
    }
    for medium in &manifest.media {
        if medium.provenance.status == ProvenanceStatus::Synthetic {
            lines.push(line(
                LineKind::Synthetic,
                &medium.id,
                medium.provenance.reasons.clone(),
            ));
        }
    }
    for (subject, value) in [
        ("disclosure.deepfake", manifest.disclosure.deepfake),
        (
            "disclosure.platformFlags.youtubeGenAi",
            manifest.disclosure.youtube_gen_ai,
        ),
    ] {
        if value == Review::Unreviewed {
            lines.push(line(LineKind::Unreviewed, subject, Vec::new()));
        }
    }
    lines
}

/// The namespaces of the `extensions` members where spec 6.4 allows one (the root,
/// media, tracks, their items, timeline scenes and shots), each once, in the order
/// of their UTF-16 code units. A member of that name anywhere else is an unknown
/// member of a later minor version, which admission reports (SCH-002). What an
/// extension holds is data of that extension and is not searched for more of them.
fn extension_namespaces(raw: &Value) -> Vec<String> {
    let mut found = BTreeSet::<(Vec<u16>, String)>::new();
    let mut take = |object: &Value| {
        if let Some(Value::Object(namespaces)) = object.get("extensions") {
            for namespace in namespaces.keys() {
                found.insert((namespace.encode_utf16().collect(), namespace.clone()));
            }
        }
    };
    take(raw);
    array(&raw["media"]).iter().for_each(&mut take);
    let timeline = &raw["timeline"];
    for track in array(&timeline["tracks"]) {
        take(track);
        array(&track["items"]).iter().for_each(&mut take);
    }
    array(&timeline["scenes"]).iter().for_each(&mut take);
    array(&timeline["shots"]).iter().for_each(&mut take);
    found.into_iter().map(|(_, namespace)| namespace).collect()
}

/// The marking an export of the imported, unedited project owes for the timeline
/// range `[start, end)`: every source region evaluated for a frame or sample
/// counts; a hidden picture track, muted tracks, muted items and silence do not. A
/// medium with provenance
/// segments counts only where the evaluated source range meets a synthetic segment
/// of the evaluated stream. `muted_tracks` names sound tracks muted for the export.
///
/// Occlusion and the instant of zero opacity inside a fade are not analysed: in
/// doubt the export is marked. A transition that fell back to a hard cut evaluates
/// no pre-roll, so none is counted.
pub fn marking(manifest: &Manifest, start: Time, end: Time, muted_tracks: &[&str]) -> Marking {
    // Flicks up to 2^53 - 1; the sums below stay far inside 128 bits.
    let flicks = |time: Time| i128::from(time.ticks());
    let (from, to) = (flicks(start), flicks(end));
    let mut reasons = BTreeSet::new();
    let mut count = |media_id: &str, stream: Stream, item: (Time, Time, Time)| {
        let (item_start, duration, source_in) = (flicks(item.0), flicks(item.1), flicks(item.2));
        let (first, last) = (item_start.max(from), (item_start + duration).min(to));
        if first >= last {
            return;
        }
        // The part of the source the item evaluates inside the range.
        let used = (
            source_in + first - item_start,
            source_in + last - item_start,
        );
        let Some(medium) = manifest
            .media
            .iter()
            .rev()
            .find(|medium| medium.id == media_id)
        else {
            return;
        };
        let provenance = &medium.provenance;
        if provenance.status != ProvenanceStatus::Synthetic {
            return;
        }
        match &provenance.segments {
            None => reasons.extend(provenance.reasons.iter().cloned()),
            Some(segments) => {
                for segment in segments {
                    let segment_start = flicks(segment.start);
                    if segment.stream == stream
                        && segment_start < used.1
                        && segment_start + flicks(segment.duration) > used.0
                    {
                        reasons.extend(segment.reasons.iter().cloned());
                    }
                }
            }
        }
    };
    let shown = (!manifest.picture.hidden)
        .then_some(&manifest.picture.items)
        .into_iter()
        .flatten();
    for item in shown {
        count(
            &item.media_id,
            Stream::Video,
            (item.start, item.duration, item.source_in),
        );
    }
    for track in &manifest.sound {
        if track.muted
            || muted_tracks.contains(&track.id.as_str())
            || linear_gain(track.gain_db) == 0.0
        {
            continue;
        }
        for item in &track.items {
            if item.muted || linear_gain(item.gain_db) == 0.0 {
                continue;
            }
            // An audio medium has exactly one stream, ordinal 0.
            count(
                &item.media_id,
                Stream::Audio(0),
                (item.start, item.duration, item.source_in),
            );
        }
    }
    Marking {
        synthetic: !reasons.is_empty(),
        reasons: reasons.into_iter().collect(),
    }
}
