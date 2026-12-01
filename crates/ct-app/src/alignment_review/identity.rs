//! Captured sources, complete movement relationships and nonreusable review authority.
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;

use ct_model::{Clip, ClipId, ClipSource, EditError, MediaItem, Project, Time};

use crate::EditorApp;
use crate::media_library::EntryStatus;
use crate::scoped_editor::EditorOwner;
use crate::transcription_review::worker::SourceSnapshot;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Error {
    Selection,
    Source,
    Locked,
    Magnetic,
    Relationships,
    Clock,
    Stale,
    Nonliteral,
    Edit(EditError),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Selection => {
                f.write_str("choose one reference and distinct targets from the selected clips")
            }
            Self::Source => {
                f.write_str("the selected original audio source is unavailable or unsupported")
            }
            Self::Locked => f.write_str("the selected scope or an affected partner is locked"),
            Self::Magnetic => f.write_str("alignment requires nonmagnetic target tracks"),
            Self::Relationships => {
                f.write_str("the reference and each target must belong to separate movement groups")
            }
            Self::Clock => {
                f.write_str("the proposed source or timeline clock is outside the supported range")
            }
            Self::Stale => f.write_str(
                "the reviewed alignment no longer belongs to this source and editor state",
            ),
            Self::Nonliteral => f.write_str(
                "the move would change more than the reviewed positions and caption follow",
            ),
            Self::Edit(error) => std::fmt::Display::fmt(error, f),
        }
    }
}

impl std::error::Error for Error {}

impl From<EditError> for Error {
    fn from(value: EditError) -> Self {
        Self::Edit(value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg(test)]
pub(super) struct Roles {
    pub reference: ClipId,
    pub target: ClipId,
}

#[derive(Debug, Clone)]
pub(super) struct SelectionOwner(Arc<()>);

impl Default for SelectionOwner {
    fn default() -> Self {
        Self::new()
    }
}

impl SelectionOwner {
    pub fn new() -> Self {
        Self(Arc::new(()))
    }

    pub fn rotate(&mut self) {
        *self = Self::new();
    }

    pub fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

#[derive(Debug)]
pub(super) struct Source {
    pub clip: Clip,
    pub media: MediaItem,
    pub path: PathBuf,
    pub global_index: usize,
    pub crop: Range<Time>,
    pub generation: u64,
    pub file: SourceSnapshot,
}

pub(super) const MAX_TARGETS: usize = 8;

fn selection(app: &EditorApp) -> Result<&[ClipId], Error> {
    let selected = app.state.selection.as_slice();
    if !(2..=MAX_TARGETS + 1).contains(&selected.len())
        || selected.iter().collect::<HashSet<_>>().len() != selected.len()
    {
        return Err(Error::Selection);
    }
    if app.is_focused_scope_locked() {
        return Err(Error::Locked);
    }
    if app.is_dragging_edit() || app.has_open_live_edit() {
        return Err(Error::Stale);
    }
    Ok(selected)
}

struct SourceInfo<'a> {
    clip: &'a Clip,
    item: &'a MediaItem,
    global_index: usize,
    generation: u64,
    crop: Range<Time>,
}

fn source_info(app: &EditorApp, id: ClipId) -> Result<SourceInfo<'_>, Error> {
    let at = app.project().timeline.find(id).ok_or(Error::Source)?;
    let track = &app.project().timeline.tracks[at.track];
    let clip = &track.clips[at.index];
    if track.locked {
        return Err(Error::Locked);
    }
    if !clip.speed.is_normal()
        || clip.duration <= Time::ZERO
        || clip.duration > Time::from_millis(60_000)
        || clip.start < Time::ZERO
    {
        return Err(Error::Clock);
    }
    let source_end = i128::from(clip.source_in.ticks()) + i128::from(clip.duration.ticks());
    let own_end = i128::from(clip.start.ticks()) + i128::from(clip.duration.ticks());
    let source_end = Time(i64::try_from(source_end).map_err(|_| Error::Clock)?);
    i64::try_from(own_end).map_err(|_| Error::Clock)?;
    let ClipSource::Media {
        media,
        video_stream,
        audio_stream: Some(global_index),
    } = clip.source
    else {
        return Err(Error::Source);
    };
    let item = app.project().media(media).ok_or(Error::Source)?;
    let mut matching = item
        .info
        .audio
        .iter()
        .filter(|audio| audio.index == global_index);
    let audio = matching.next().ok_or(Error::Source)?;
    if matching.next().is_some()
        || !(1..=2).contains(&audio.channels)
        || audio.sample_rate == 0
        || item
            .info
            .video
            .iter()
            .any(|video| video.index == global_index)
        || item.info.is_still_image
        || item.info.duration <= Time::ZERO
        || item.info.duration > Time::from_millis(600_000)
        || video_stream.is_some_and(|index| {
            item.info
                .video
                .iter()
                .filter(|video| video.index == index)
                .count()
                != 1
                || item.info.audio.iter().any(|audio| audio.index == index)
        })
    {
        return Err(Error::Source);
    }
    let entry = app.media.get(media).ok_or(Error::Source)?;
    if entry.status != EntryStatus::Ready
        || entry.path != item.path
        || entry.info.as_ref() != Some(&item.info)
    {
        return Err(Error::Source);
    }
    Ok(SourceInfo {
        clip,
        item,
        global_index,
        generation: entry.generation(),
        crop: clip.source_in..source_end,
    })
}

fn source(app: &EditorApp, id: ClipId) -> Result<Source, Error> {
    let SourceInfo {
        clip,
        item,
        global_index,
        generation,
        crop,
    } = source_info(app, id)?;
    let file = SourceSnapshot::capture(&item.path).map_err(|_| Error::Source)?;
    Ok(Source {
        clip: clip.clone(),
        media: item.clone(),
        path: item.path.clone(),
        global_index,
        crop,
        generation,
        file,
    })
}

/// Saved movement authority only. Provenance Clip.link must never recouple an
/// explicitly unlinked source. Locked members deliberately remain in this closure.
fn closure(project: &Project, seed: ClipId) -> Result<Vec<ClipId>, Error> {
    let mut by_edit = HashMap::new();
    let mut by_sync = HashMap::new();
    let mut clips = HashMap::new();
    for track in &project.timeline.tracks {
        for clip in &track.clips {
            if clips.insert(clip.id, clip).is_some() {
                return Err(Error::Relationships);
            }
            if let Some(link) = clip.edit_link {
                by_edit.entry(link).or_insert_with(Vec::new).push(clip.id);
            }
            if let Some(group) = clip.sync_group {
                by_sync.entry(group).or_insert_with(Vec::new).push(clip.id);
            }
        }
    }
    let mut pending = vec![seed];
    let mut reached = HashSet::new();
    while let Some(id) = pending.pop() {
        if !reached.insert(id) {
            continue;
        }
        let clip = clips.get(&id).ok_or(Error::Relationships)?;
        if let Some(link) = clip.edit_link {
            pending.extend(&by_edit[&link]);
        }
        if let Some(group) = clip.sync_group {
            pending.extend(&by_sync[&group]);
        }
    }
    Ok(project
        .timeline
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .filter(|clip| reached.contains(&clip.id))
        .map(|clip| clip.id)
        .collect())
}

struct Groups {
    reference: Vec<ClipId>,
    targets: Vec<Vec<ClipId>>,
}

fn admission(app: &EditorApp, reference: ClipId, targets: &[ClipId]) -> Result<Groups, Error> {
    let selected = selection(app)?;
    if !(1..=MAX_TARGETS).contains(&targets.len())
        || !selected.contains(&reference)
        || targets
            .iter()
            .any(|id| *id == reference || !selected.contains(id))
        || targets.iter().collect::<HashSet<_>>().len() != targets.len()
    {
        return Err(Error::Selection);
    }
    let mut owned = HashSet::new();
    let mut admit_group = |seed, target| {
        source_info(app, seed)?;
        let ids = closure(app.project(), seed)?;
        if ids.iter().any(|id| !owned.insert(*id)) {
            return Err(Error::Relationships);
        }
        for id in &ids {
            let at = app
                .project()
                .timeline
                .find(*id)
                .ok_or(Error::Relationships)?;
            let track = &app.project().timeline.tracks[at.track];
            if track.locked {
                return Err(Error::Locked);
            }
            if target && track.magnetic {
                return Err(Error::Magnetic);
            }
        }
        Ok(ids)
    };
    Ok(Groups {
        reference: admit_group(reference, false)?,
        targets: targets
            .iter()
            .map(|id| admit_group(*id, true))
            .collect::<Result<_, _>>()?,
    })
}

/// Paint-time admission scans metadata/relationships only: no Project/Clip
/// payload clones and no file-system observations. Capture belongs to Analyze.
pub(super) fn eligible_targets(app: &EditorApp, reference: ClipId, targets: &[ClipId]) -> bool {
    admission(app, reference, targets).is_ok()
}

#[cfg(test)]
pub(super) fn eligible(app: &EditorApp, roles: Roles) -> bool {
    eligible_targets(app, roles.reference, &[roles.target])
}

#[derive(Debug)]
pub(super) struct Stamp {
    pub reference: Source,
    pub targets: Vec<Source>,
    pub original: Arc<Project>,
    pub root: Arc<Project>,
    pub scope: Vec<ClipId>,
    document: u64,
    document_path: Option<PathBuf>,
    editor: EditorOwner,
    owner: SelectionOwner,
    epoch: u64,
    revision: u64,
    selection: Vec<ClipId>,
    reference_ids: Vec<ClipId>,
    pub target_groups: Vec<Vec<ClipId>>,
}

impl Stamp {
    #[cfg(test)]
    pub fn capture(app: &EditorApp, roles: Roles, owner: &SelectionOwner) -> Result<Self, Error> {
        Self::capture_targets(app, roles.reference, &[roles.target], owner)
    }

    pub fn capture_targets(
        app: &EditorApp,
        reference: ClipId,
        targets: &[ClipId],
        owner: &SelectionOwner,
    ) -> Result<Self, Error> {
        let groups = admission(app, reference, targets)?;
        Ok(Self {
            reference: source(app, reference)?,
            targets: targets
                .iter()
                .map(|id| source(app, *id))
                .collect::<Result<_, _>>()?,
            original: Arc::new(app.project().clone()),
            root: Arc::new(app.root_project().clone()),
            scope: app.doc.editor.path().to_vec(),
            document: app.doc.instance_id(),
            document_path: app.doc.path.clone(),
            editor: app.doc.editor.owner(),
            owner: owner.clone(),
            epoch: app.doc.editor.identity_epoch(),
            revision: app.doc.editor.revision(),
            selection: app.state.selection.clone(),
            reference_ids: groups.reference,
            target_groups: groups.targets,
        })
    }

    #[cfg(test)]
    pub fn target_ids(&self) -> &[ClipId] {
        &self.target_groups[0]
    }

    pub fn reference_ids(&self) -> &[ClipId] {
        &self.reference_ids
    }

    pub fn files_current(&self) -> bool {
        self.reference.file.matches(&self.reference.path)
            && self
                .targets
                .iter()
                .all(|source| source.file.matches(&source.path))
    }

    pub fn current(&self, app: &EditorApp, owner: &SelectionOwner) -> bool {
        let entry_current = |source: &Source| {
            app.media.get(source.media.id).is_some_and(|entry| {
                entry.status == EntryStatus::Ready
                    && entry.path == source.path
                    && entry.info.as_ref() == Some(&source.media.info)
                    && entry.generation() == source.generation
            })
        };
        self.owner.same(owner)
            && self.document == app.doc.instance_id()
            && self.document_path == app.doc.path
            && self.editor == app.doc.editor.owner()
            && self.epoch == app.doc.editor.identity_epoch()
            && self.revision == app.doc.editor.revision()
            && self.scope == app.doc.editor.path()
            && self.selection == app.state.selection
            && selection(app).is_ok()
            && self.original.as_ref() == app.project()
            && self.root.as_ref() == app.root_project()
            && entry_current(&self.reference)
            && self.targets.iter().all(entry_current)
            && self.files_current()
    }
}
