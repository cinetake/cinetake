//! Scoped identities and clocks for nested timelines. Serialized child IDs stay local.

use crate::composition::{SourceMap, visible_span};
use ct_model::{Clip, ClipId, ClipSource, Project, Time, Timeline};
use std::collections::{HashMap, HashSet};

/// Runtime identities are assigned from unused IDs, never by a lossy path hash.
pub(crate) struct Scopes {
    clips: HashMap<Vec<ClipId>, ClipId>,
    captions: HashMap<(Vec<ClipId>, u64), u64>,
}

impl Scopes {
    pub(crate) fn new(project: &Project) -> Self {
        let mut used: HashSet<u64> = project
            .timeline
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .map(|clip| clip.id.0)
            .collect();
        used.extend(project.timeline.captions.cues.iter().map(|cue| cue.id.0));
        let mut next = 1;
        let mut out = Self {
            clips: HashMap::new(),
            captions: HashMap::new(),
        };
        out.collect(&project.timeline, &mut Vec::new(), &mut used, &mut next);
        out
    }

    fn collect(
        &mut self,
        timeline: &Timeline,
        path: &mut Vec<ClipId>,
        used: &mut HashSet<u64>,
        next: &mut u64,
    ) {
        for cue in &timeline.captions.cues {
            let id = if path.is_empty() {
                cue.id.0
            } else {
                allocate(used, next)
            };
            self.captions.insert((path.clone(), cue.id.0), id);
        }
        for clip in timeline.tracks.iter().flat_map(|track| &track.clips) {
            let id = if path.is_empty() {
                clip.id
            } else {
                ClipId(allocate(used, next))
            };
            path.push(clip.id);
            self.clips.insert(path.clone(), id);
            if let ClipSource::Group(group) = &clip.source {
                self.collect(&group.timeline, path, used, next);
            }
            path.pop();
        }
    }

    pub(crate) fn clip(&self, path: &[ClipId], id: ClipId) -> ClipId {
        let mut key = path.to_vec();
        key.push(id);
        self.clips[&key]
    }

    pub(crate) fn caption(&self, path: &[ClipId], id: u64) -> u64 {
        self.captions[&(path.to_vec(), id)]
    }
}

fn allocate(used: &mut HashSet<u64>, next: &mut u64) -> u64 {
    while !used.insert(*next) {
        *next += 1;
    }
    let id = *next;
    *next += 1;
    id
}

/// A child composition shares settings and media, with a transparent background and
/// no repeated project watermark. Track and caption IDs remain local to this scope.
pub(crate) fn child_project(project: &Project, group: &ct_model::Group) -> Project {
    let mut child = Project::default();
    child.settings = project.settings.clone();
    child.settings.canvas = group.canvas.unwrap_or(project.settings.canvas);
    child.settings.background = [0; 4];
    child.settings.watermark = None;
    child.media = project.media.clone();
    child.timeline = group.timeline.clone();
    child
}

pub(crate) struct FrameRequest<'a> {
    pub id: ClipId,
    pub clip: &'a Clip,
    pub map: SourceMap,
    pub span: (Time, Time),
}

/// Visible media leaves, including hidden matte inputs, at root timeline time `time`.
pub(crate) fn frames(project: &Project, time: Time) -> Vec<FrameRequest<'_>> {
    let scopes = Scopes::new(project);
    let mut out = Vec::new();
    collect_frames(
        project,
        &project.timeline,
        time,
        &[],
        &[],
        (Time(i64::MIN), Time(i64::MAX)),
        &scopes,
        &mut out,
    );
    out
}

/// Also prepares short clips that start and end inside the preroll interval.
pub(crate) fn frames_ahead(project: &Project, time: Time, ahead: Time) -> Vec<FrameRequest<'_>> {
    let mut starts = Vec::new();
    collect_starts(project, &project.timeline, &[], &mut starts);
    let mut out = frames(project, time);
    for start in starts
        .into_iter()
        .filter(|start| *start > time && *start - time < ahead)
    {
        for request in frames(project, start) {
            if !out.iter().any(|kept| kept.id == request.id) {
                out.push(request);
            }
        }
    }
    out
}

fn collect_starts(
    project: &Project,
    timeline: &Timeline,
    parents: &[SourceMap],
    out: &mut Vec<Time>,
) {
    for track in timeline.tracks.iter().filter(|track| !track.hidden) {
        for (index, clip) in track.clips.iter().enumerate() {
            if let Some(start) = root_time(visible_span(track, index).0, parents) {
                out.push(start);
            }
            if let ClipSource::Group(group) = &clip.source {
                let mut nested = parents.to_vec();
                nested.push(SourceMap::of(project, clip));
                collect_starts(project, &group.timeline, &nested, out);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_frames<'a>(
    project: &Project,
    timeline: &'a Timeline,
    time: Time,
    path: &[ClipId],
    parents: &[SourceMap],
    outer: (Time, Time),
    scopes: &Scopes,
    out: &mut Vec<FrameRequest<'a>>,
) {
    for (track, clip) in crate::mattes::required_on(timeline, time) {
        let track = &timeline.tracks[track];
        let index = track
            .clips
            .iter()
            .position(|candidate| candidate.id == clip.id)
            .expect("visible clip belongs to track");
        let span = visible_span(track, index);
        let span = (
            root_time(span.0, parents).unwrap_or(outer.0).max(outer.0),
            root_time(span.1, parents).unwrap_or(outer.1).min(outer.1),
        );
        let mut map = SourceMap::of(project, clip);
        match &clip.source {
            ClipSource::Group(group) => {
                let local = map.at(time);
                let mut nested_path = path.to_vec();
                nested_path.push(clip.id);
                let mut nested_parents = parents.to_vec();
                nested_parents.push(map);
                collect_frames(
                    project,
                    &group.timeline,
                    local,
                    &nested_path,
                    &nested_parents,
                    span,
                    scopes,
                    out,
                );
            }
            ClipSource::Media {
                video_stream: Some(_),
                ..
            } => {
                map.parents = parents.to_vec();
                out.push(FrameRequest {
                    id: scopes.clip(path, clip.id),
                    clip,
                    map,
                    span,
                });
            }
            _ => {}
        }
    }
}

fn root_time(mut time: Time, parents: &[SourceMap]) -> Option<Time> {
    for parent in parents.iter().rev() {
        time = parent.start + parent.speed.timeline_len(time - parent.source_in)?;
    }
    Some(time)
}
