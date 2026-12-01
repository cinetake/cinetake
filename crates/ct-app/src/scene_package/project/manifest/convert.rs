//! From the checked JSON to the typed model. Everything read here passed the schema
//! and the profile, so a member has its type and the one video track exists.

use super::model::*;
use crate::scene_package::reader::{
    self,
    report::Report,
    semantic::{array, string, uint},
};
use ct_model::{FrameRate, Time};
use serde_json::Value;

pub(super) fn convert(raw: Value, approximations: Vec<Approximation>, report: Report) -> Manifest {
    let owned = |value: &Value, key: &str| string(value, key).to_owned();
    let optional = |value: &Value, key: &str| value[key].as_str().map(str::to_owned);
    let time = |value: &Value, key: &str| Time::from_ticks(uint(value, key) as i64);
    let time_or_zero =
        |value: &Value, key: &str| Time::from_ticks(value[key].as_u64().unwrap_or(0) as i64);
    let rate = |value: &Value| FrameRate::new(uint(value, "num") as u32, uint(value, "den") as u32);
    let flag = |value: &Value, key: &str| value[key] == true;
    let decibels = |value: &Value| value["gainDb"].as_f64().unwrap_or(0.0);
    let ids = |list: &Value| array(list).iter().map(|entry| owned(entry, "id")).collect();
    let audio_format = |value: &Value| AudioFormat {
        sample_rate: uint(value, "sampleRate") as u32,
        channels: uint(value, "channels") as u8,
        language: optional(value, "language"),
    };
    let review = |value: &Value| match value.as_str() {
        Some("yes") => Review::Yes,
        Some("no") => Review::No,
        _ => Review::Unreviewed,
    };

    let canvas = &raw["canvas"];
    let disclosure = &raw["disclosure"];
    let timeline = &raw["timeline"];
    let media = array(&raw["media"])
        .iter()
        .filter_map(|medium| {
            let format = match string(medium, "kind") {
                "video" => Format::Video {
                    width: uint(medium, "width") as u32,
                    height: uint(medium, "height") as u32,
                    frame_rate: rate(&medium["frameRate"]),
                    audio_streams: array(&medium["audioStreams"])
                        .iter()
                        .map(audio_format)
                        .collect(),
                },
                "audio" => Format::Audio(audio_format(medium)),
                _ => return None,
            };
            let rights = &medium["rights"];
            Some(Medium {
                id: owned(medium, "id"),
                name: optional(medium, "name"),
                path: owned(medium, "path"),
                duration: time(medium, "duration"),
                format,
                provenance: provenance(&medium["provenance"]),
                rights: Rights {
                    redistributable: flag(rights, "redistributable"),
                    license: owned(rights, "license"),
                    source: owned(rights, "source"),
                    attribution: optional(rights, "attribution"),
                    license_path: optional(rights, "licensePath"),
                },
            })
        })
        .collect();
    let tracks = array(&timeline["tracks"]);
    let base = tracks
        .iter()
        .find(|track| string(track, "kind") == "video")
        .expect("the profile admits exactly one video track");
    let picture = PictureTrack {
        id: owned(base, "id"),
        name: optional(base, "name"),
        hidden: flag(base, "hidden"),
        items: array(&base["items"])
            .iter()
            .map(|item| PictureItem {
                id: owned(item, "id"),
                media_id: owned(item, "mediaId"),
                start: time(item, "start"),
                duration: time(item, "duration"),
                source_in: time_or_zero(item, "sourceIn"),
            })
            .collect(),
        transitions: array(&base["transitions"])
            .iter()
            .map(|transition| Transition {
                id: owned(transition, "id"),
                from_item: owned(transition, "fromItem"),
                to_item: owned(transition, "toItem"),
                kind: match string(transition, "type") {
                    "fadeThroughBlack" => TransitionKind::FadeThroughBlack {
                        half: time(transition, "outDuration"),
                    },
                    declared => TransitionKind::HardCut {
                        declared: declared.to_owned(),
                    },
                },
            })
            .collect(),
    };
    let sound = tracks
        .iter()
        .filter(|track| string(track, "kind") == "audio")
        .map(|track| SoundTrack {
            id: owned(track, "id"),
            name: optional(track, "name"),
            role: match string(track, "role") {
                "narration" => SoundRole::Narration,
                "music" => SoundRole::Music,
                _ => SoundRole::Effects,
            },
            language: optional(track, "language"),
            gain_db: decibels(track),
            muted: flag(track, "muted"),
            items: array(&track["items"])
                .iter()
                .map(|item| SoundItem {
                    id: owned(item, "id"),
                    media_id: owned(item, "mediaId"),
                    start: time(item, "start"),
                    duration: time(item, "duration"),
                    source_in: time_or_zero(item, "sourceIn"),
                    gain_db: decibels(item),
                    fade_in: time_or_zero(item, "fadeIn"),
                    fade_out: time_or_zero(item, "fadeOut"),
                    muted: flag(item, "muted"),
                })
                .collect(),
        })
        .collect();
    let captions = array(&timeline["captionTracks"]).first().map(|track| {
        let style = &track["style"];
        let fraction = |key: &str| style[key].as_f64().expect("schema fraction");
        let cues = array(&track["cues"]);
        CaptionTrack {
            id: owned(track, "id"),
            name: optional(track, "name"),
            language: owned(track, "language"),
            style: CaptionStyle {
                size_fraction: fraction("sizeFraction"),
                bottom_fraction: fraction("bottomFraction"),
                max_width_fraction: fraction("maxWidthFraction"),
                text_color: owned(style, "textColor"),
                outline_color: optional(style, "outlineColor"),
                outline_width: style["outlineWidth"].as_f64(),
            },
            cues: cues
                .iter()
                .map(|cue| Cue {
                    id: optional(cue, "id"),
                    start: time(cue, "start"),
                    end: time(cue, "end"),
                    text: owned(cue, "text"),
                })
                .collect(),
            cues_with_words: cues.iter().filter(|cue| cue.get("words").is_some()).count(),
        }
    });
    let chapters = array(&timeline["chapters"])
        .iter()
        .map(|chapter| Chapter {
            id: owned(chapter, "id"),
            start: time(chapter, "start"),
            title: owned(chapter, "title"),
        })
        .collect();
    Manifest {
        package_id: owned(&raw, "id"),
        project_ref: owned(&raw["origin"], "projectRef"),
        revision: owned(&raw["origin"], "revision"),
        language: optional(&raw, "language"),
        canvas: Canvas {
            width: uint(canvas, "width") as u32,
            height: uint(canvas, "height") as u32,
            frame_rate: rate(&canvas["frameRate"]),
            sample_rate: uint(canvas, "sampleRate") as u32,
        },
        disclosure: Disclosure {
            deepfake: review(&disclosure["deepfake"]),
            youtube_gen_ai: review(&disclosure["platformFlags"]["youtubeGenAi"]),
            reviewed_by: disclosure
                .get("reviewedBy")
                .map(|by| (owned(by, "name"), owned(by, "reviewedAt"))),
        },
        media,
        duration: time(timeline, "duration"),
        picture,
        sound,
        captions,
        chapters,
        scenes: ids(&timeline["scenes"]),
        shots: ids(&timeline["shots"]),
        approximations,
        files: reader::inventory(&raw),
        raw,
        report,
    }
}

fn provenance(value: &Value) -> Provenance {
    let reasons = |value: &Value| {
        array(&value["reasons"])
            .iter()
            .map(|reason| reason.as_str().expect("schema reason").to_owned())
            .collect()
    };
    Provenance {
        status: match string(value, "status") {
            "synthetic" => ProvenanceStatus::Synthetic,
            "declaredNonSynthetic" => ProvenanceStatus::DeclaredNonSynthetic,
            _ => ProvenanceStatus::Unknown,
        },
        reasons: reasons(value),
        asserted_by: value.get("assertedBy").map(|by| AssertedBy {
            kind: match string(by, "kind") {
                "user" => Asserter::User,
                _ => Asserter::Generator,
            },
            name: string(by, "name").to_owned(),
        }),
        segments: value.get("segments").map(|segments| {
            array(segments)
                .iter()
                .map(|segment| Segment {
                    stream: match segment["stream"].as_u64() {
                        Some(ordinal) => Stream::Audio(ordinal as u8),
                        None => Stream::Video,
                    },
                    start: Time::from_ticks(uint(segment, "start") as i64),
                    duration: Time::from_ticks(uint(segment, "duration") as i64),
                    reasons: reasons(segment),
                })
                .collect()
        }),
        segments_complete: value["segmentsComplete"].as_bool(),
    }
}
