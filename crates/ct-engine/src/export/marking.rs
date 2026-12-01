//! The marking an export owes for the synthetic media it shows or plays.
//!
//! A media item may carry a statement about where its content comes from
//! ([`ct_model::provenance`]). An export counts every source region that is
//! evaluated for one of its frames or samples, and is marked when a counted region
//! is synthetic, with the reasons of all of them (Scene Package format, section
//! 11.3). It is computed from the project as it is edited, before anything is
//! rendered, because a file's metadata is written with its header.
//!
//! What is evaluated is found with the renderer's own rules:
//!
//! - Pictures, frame by frame, as the scene is built ([`crate::composition`]): the
//!   clips of visible tracks and of tracks used as mattes, over their own range and
//!   over the halves of the transitions around it, at the source time the frame
//!   shows, which holds for held frames and reaches beyond a cut during a
//!   transition. A clip that is drawn at opacity 0 is not decoded and not counted,
//!   so of a fade through black each side counts in its own half. Media used as a
//!   matte and the frozen frame of a freeze region count as well. Occlusion by
//!   other layers is not analysed: in doubt the export is marked.
//! - Sound, clip by clip, as the mixer plays it ([`crate::mixer`]): the clips of
//!   tracks that are not muted and not at volume 0, over their own range, unless
//!   the clip is a still or silent at every point of its volume. What lies beyond
//!   the end of a file is silence and is not counted.
//! - Nested timelines are followed with their own tracks and their own clocks.
//!
//! A medium whose statement names segments counts only where the evaluated range
//! of that stream meets one of them. Outside its segments such a medium is not
//! synthetic by its statement, also where the segments are not complete: it is
//! unknown there, and unknown is not counted.

use std::collections::BTreeSet;

use ct_model::provenance::Stream;
use ct_model::{ClipSource, FrameRate, MediaId, Project, Time, Timeline, matte::MatteSource};

use super::{ExportJob, ExportKind};
use crate::composition::{SourceMap, transition_effect};

/// What an export says about synthetic media in it: the reasons of every counted
/// region, each once and sorted. Without a reason there is no marking.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Marking {
    pub reasons: Vec<String>,
}

impl Marking {
    pub fn is_synthetic(&self) -> bool {
        !self.reasons.is_empty()
    }

    /// The metadata of a marked file, in the order it is written: a sentence for
    /// people, and two keys other tools read. Empty when nothing counted is
    /// synthetic: an export that counts nothing writes none of the keys.
    pub fn tags(&self) -> Vec<(String, String)> {
        if self.reasons.is_empty() {
            return Vec::new();
        }
        let reasons = self.reasons.join(", ");
        let mut kinds = Vec::new();
        for reason in &self.reasons {
            let kind = match reason.as_str() {
                "ai-image" => "images",
                "ai-music" => "music",
                "ai-text" => "text",
                "ai-video" => "video",
                "ai-voice" => "narration",
                _ => "media",
            };
            if !kinds.contains(&kind) {
                kinds.push(kind);
            }
        }
        let description = match kinds.as_slice() {
            [rest @ .., last] if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
            _ => kinds.join(", "),
        };
        vec![
            (
                "comment".into(),
                format!("Contains AI-generated {description}."),
            ),
            ("synthetic_media".into(), "true".into()),
            ("ai_disclosure".into(), reasons),
        ]
    }
}

/// The marking of what `job` exports of `project`: its pictures when it has
/// pictures, its sound when it has sound.
pub fn of_job(project: &Project, job: &ExportJob) -> Marking {
    let (pictures, sound) = match &job.kind {
        ExportKind::Video { audio, .. } => (Some(job.frame_rate), audio.is_some()),
        ExportKind::Gif => (Some(job.frame_rate), false),
        ExportKind::Audio(_) => (None, true),
    };
    of_range(project, job.range, pictures, sound)
}

/// The marking of one exported picture, the frame at `at`.
pub fn of_frame(project: &Project, at: Time) -> Marking {
    let mut found = Found::new(project);
    if found.possible {
        pictures(project, &project.timeline, at, at, &mut found);
    }
    found.marking()
}

/// The marking of the timeline range `[range.0, range.1)`: of its pictures at
/// `frames` a second, when that is given, and of its sound when `sound` is set.
pub fn of_range(
    project: &Project,
    range: (Time, Time),
    frames: Option<FrameRate>,
    sound: bool,
) -> Marking {
    let mut found = Found::new(project);
    if !found.possible || range.1 <= range.0 {
        return found.marking();
    }
    if let Some(rate) = frames {
        // Keep the export's original frame grid. The coarse spans can overlap
        // (layers and transitions), so visit each frame at most once.
        let mut visited = 0;
        for (start, end) in candidate_spans(project, range) {
            let offset = start - range.0;
            let mut index = rate.frame_at(offset).max(visited);
            if rate.time_of_frame(index) < offset {
                index += 1;
            }
            loop {
                let at = range.0 + rate.time_of_frame(index);
                if at >= end {
                    break;
                }
                let next = range.0 + rate.time_of_frame(index + 1);
                pictures(project, &project.timeline, at, next, &mut found);
                index += 1;
            }
            visited = index;
        }
    }
    if sound {
        sounds(project, &project.timeline, range, &mut found);
    }
    found.marking()
}

/// Conservative outer bounds. Nested groups are evaluated with their own clocks
/// in `pictures`. Hidden tracks are included because another track may use them
/// as a matte. A media matte is evaluated over its owner's visible span.
fn candidate_spans(project: &Project, range: (Time, Time)) -> Vec<(Time, Time)> {
    use ct_model::provenance::ProvenanceStatus;
    let synthetic: std::collections::HashSet<_> = project
        .media
        .iter()
        .filter(|m| {
            m.provenance
                .as_ref()
                .is_some_and(|p| p.status == ProvenanceStatus::Synthetic)
        })
        .map(|m| m.id)
        .collect();
    let mut spans = Vec::new();
    for track in &project.timeline.tracks {
        for (index, clip) in track.clips.iter().enumerate() {
            let candidate = match &clip.source {
                ClipSource::Group(_) => true,
                ClipSource::Media {
                    media,
                    video_stream: Some(_),
                    ..
                } => synthetic.contains(media),
                _ => false,
            };
            if candidate
                || clip.effects.matte.is_some_and(
                    |m| matches!(m.source, MatteSource::Media(id) if synthetic.contains(&id)),
                )
            {
                let (start, end) = crate::composition::visible_span(track, index);
                let span = (start.max(range.0), end.min(range.1));
                if span.0 < span.1 {
                    spans.push(span);
                }
            }
        }
    }
    spans.sort_unstable();
    spans
}

struct Found<'a> {
    project: &'a Project,
    /// Whether any medium of the project is stated to be synthetic at all.
    possible: bool,
    reasons: BTreeSet<String>,
}

impl<'a> Found<'a> {
    fn new(project: &'a Project) -> Self {
        let possible = project.media.iter().any(|item| {
            item.provenance.as_ref().is_some_and(|statement| {
                statement.status == ct_model::provenance::ProvenanceStatus::Synthetic
            })
        });
        Self {
            project,
            possible,
            reasons: BTreeSet::new(),
        }
    }

    /// Counts `stream` of `media` from `start` to `end` of the medium's time.
    fn count(&mut self, media: MediaId, stream: Stream, start: Time, end: Time) {
        let statement = self
            .project
            .media(media)
            .and_then(|m| m.provenance.as_ref());
        if let Some(statement) = statement {
            for reason in statement.reasons_within(stream, start, end) {
                if !self.reasons.contains(reason) {
                    self.reasons.insert(reason.to_owned());
                }
            }
        }
    }

    fn marking(self) -> Marking {
        let mut reasons: Vec<String> = self.reasons.into_iter().collect();
        // The order of the format's reference: by UTF-16 code units.
        reasons.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
        Marking { reasons }
    }
}

/// The pictures of `timeline` that the frame at `at` evaluates; `next` is the time
/// of the frame after it, so that what the frame stands for is a range of source.
fn pictures(project: &Project, timeline: &Timeline, at: Time, next: Time, found: &mut Found) {
    for (track, clip) in crate::mattes::required_on(timeline, at) {
        let track = &timeline.tracks[track];
        // A clip that is drawn with no opacity is not decoded.
        let own = clip.transform.evaluated(at - clip.start).opacity;
        if own.clamp(0.0, 1.0) * transition_effect(track, clip, at).opacity <= 0.0 {
            continue;
        }
        let map = SourceMap::of(project, clip);
        // What the frame stands for: the source up to where the next frame starts,
        // or the one instant it shows where the source does not move (a held frame).
        let (from, to) = (map.at(at), map.at(next));
        let (from, to) = (from.min(to), from.max(to));
        let to = to.max(from + Time(1));
        match &clip.source {
            ClipSource::Group(group) => {
                pictures(project, &group.timeline, map.at(at), map.at(next), found);
            }
            ClipSource::Media {
                media,
                video_stream: Some(_),
                ..
            } => {
                found.count(*media, Stream::Video, from, to);
                if let Some(frozen) = &clip.effects.freeze {
                    found.count(*media, Stream::Video, frozen.frame, frozen.frame + Time(1));
                }
            }
            _ => {}
        }
        if let Some(matte) = clip.effects.matte
            && let MatteSource::Media(media) = matte.source
        {
            let shown = clip.source_time(at);
            found.count(media, Stream::Video, shown, shown + Time(1));
        }
    }
}

/// The sound of `timeline` that an export of `[range.0, range.1)` plays.
fn sounds(project: &Project, timeline: &Timeline, range: (Time, Time), found: &mut Found) {
    for track in &timeline.tracks {
        if track.muted || track.volume <= 0.0 {
            continue;
        }
        for clip in &track.clips {
            let volume = &clip.audio.volume;
            let silent = if volume.keyframes.is_empty() {
                volume.value <= 0.0
            } else {
                volume.keyframes.iter().all(|key| key.value <= 0.0)
            };
            if silent || clip.is_still() || !clip.source.has_audio() {
                continue;
            }
            let (from, to) = (clip.start.max(range.0), clip.end().min(range.1));
            if from >= to {
                continue;
            }
            let (from, to) = (clip.source_time(from), clip.source_time(to));
            match &clip.source {
                ClipSource::Group(group) => {
                    sounds(project, &group.timeline, (from, to), found);
                }
                ClipSource::Media {
                    media,
                    audio_stream: Some(index),
                    ..
                } => {
                    let Some(item) = project.media(*media) else {
                        continue;
                    };
                    // The package names an audio stream by its place among the
                    // audio streams.
                    let ordinal = item.info.audio.iter().position(|a| a.index == *index);
                    let Some(ordinal) = ordinal.and_then(|n| u8::try_from(n).ok()) else {
                        continue;
                    };
                    // Beyond the end of the file there is silence.
                    let (from, to) = (from.max(Time::ZERO), to.min(item.info.duration));
                    if from < to {
                        found.count(*media, Stream::Audio(ordinal), from, to);
                    }
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests;
