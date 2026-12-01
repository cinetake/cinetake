//! Explicit whole-focused-mix quiet review, separate from selected-source review.
use super::{CutError, Phase, Settings, cuts};
use crate::{EditorApp, actions::Action, media_library::EntryStatus, scoped_editor::EditorOwner};
use ct_engine::silence_analysis::{Limits, SAMPLE_RATE, composition as engine};
use ct_model::{ClipId, ClipSource, MediaId, MediaItem, Project, Time, Timeline};
use egui::Context;
use std::{ops::Range, sync::Arc, time::Duration};

pub mod batch;
mod batch_panel;
pub(super) mod panel;

#[derive(Clone)]
struct MediaStamp {
    item: MediaItem,
    generation: u64,
}
struct Stamp {
    document: u64,
    owner: EditorOwner,
    epoch: u64,
    revision: u64,
    focus: Vec<ClipId>,
    selection: Vec<ClipId>,
    project: Arc<Project>,
    media: Vec<MediaStamp>,
    settings: Settings,
    end: Time,
}

fn idle(app: &EditorApp) -> bool {
    !app.has_open_live_edit()
        && !app.is_dragging_edit()
        && !app.is_focused_scope_locked()
        && !app.is_recorder_open()
        && !app.is_placing_narration()
        && !app.is_placing_recording()
        && app.state.pending.is_none()
        && app.is_enabled(Action::AddMarker)
}

fn media_ready(app: &EditorApp, id: MediaId) -> bool {
    app.project().media(id).is_some_and(|item| {
        app.media.get(id).is_some_and(|entry| {
            entry.status == EntryStatus::Ready
                && entry.path == item.path
                && entry.info.as_ref() == Some(&item.info)
        })
    })
}

impl Stamp {
    fn capture(app: &EditorApp) -> Option<Self> {
        if !idle(app) {
            return None;
        }
        let end = engine::scope_end(app.project()).ok()?;
        let used = engine::audio_media(app.project()).ok()?;
        let media = used
            .into_iter()
            .map(|id| {
                media_ready(app, id).then(|| MediaStamp {
                    item: app.project().media(id).unwrap().clone(),
                    generation: app.media.get(id).unwrap().generation(),
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            document: app.doc.instance_id(),
            owner: app.doc.editor.owner(),
            epoch: app.doc.editor.identity_epoch(),
            revision: app.doc.editor.revision(),
            focus: app.doc.editor.path().to_vec(),
            selection: app.state.selection.clone(),
            project: Arc::new(app.project().clone()),
            media,
            settings: app.silence_review.composition.settings,
            end,
        })
    }
    fn current(&self, app: &EditorApp) -> bool {
        idle(app)
            && self.document == app.doc.instance_id()
            && self.owner == app.doc.editor.owner()
            && self.epoch == app.doc.editor.identity_epoch()
            && self.revision == app.doc.editor.revision()
            && self.focus == app.doc.editor.path()
            && self.selection == app.state.selection
            && self.project.as_ref() == app.project()
            && self.settings == app.silence_review.composition.settings
            && self.media.iter().all(|source| {
                app.project().media(source.item.id) == Some(&source.item)
                    && media_ready(app, source.item.id)
                    && app
                        .media
                        .get(source.item.id)
                        .is_some_and(|entry| entry.generation() == source.generation)
            })
    }
}

pub struct Review {
    pub settings: Settings,
    pub(super) expanded: bool,
    task: Option<engine::Task>,
    stamp: Option<Stamp>,
    report: Option<Arc<engine::Report>>,
    phase: Phase,
    selected: Option<usize>,
    draft: Option<Range<Time>>,
    pub(super) reveal: Option<usize>,
    error: Option<String>,
    marked: batch::Marked,
}
impl Default for Review {
    fn default() -> Self {
        Self {
            settings: Default::default(),
            expanded: false,
            task: None,
            stamp: None,
            report: None,
            phase: Phase::Idle,
            selected: None,
            draft: None,
            reveal: None,
            error: None,
            marked: Default::default(),
        }
    }
}
impl Review {
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn is_busy(&self) -> bool {
        self.task.as_ref().is_some_and(|task| !task.is_finished())
    }
    pub(super) fn has_authority(&self) -> bool {
        self.task.is_some() || self.stamp.is_some() || self.report.is_some()
    }
    pub(super) fn invalidate(&mut self, phase: Phase) {
        if let Some(task) = &self.task {
            task.cancel();
        }
        self.stamp = None;
        self.report = None;
        self.selected = None;
        self.draft = None;
        self.reveal = None;
        self.error = None;
        self.marked.reset();
        self.phase = phase;
        // Never release an unfinished Task on ordinary cancel/close/replacement.
    }
}

pub fn can_start(app: &EditorApp) -> bool {
    idle(app)
        && !app.silence_review.composition.is_busy()
        && !app
            .silence_review
            .worker
            .as_ref()
            .is_some_and(super::Worker::is_busy)
        && engine::scope_end(app.project()).is_ok()
        && engine::audio_media(app.project())
            .is_ok_and(|ids| ids.into_iter().all(|id| media_ready(app, id)))
}

pub fn start(app: &mut EditorApp, ctx: &Context) -> bool {
    update(app, ctx);
    if !can_start(app) {
        return false;
    }
    let Some(stamp) = Stamp::capture(app) else {
        return false;
    };
    let request = engine::Request {
        project: Arc::clone(&stamp.project),
        settings: stamp.settings.analysis_settings(),
        limits: Limits {
            max_frames: u64::from(SAMPLE_RATE) * 600,
            max_candidates: 10_000,
        },
    };
    let task = match engine::Task::spawn(request, app.silence_review.repaint.clone()) {
        Ok(task) => task,
        Err(error) => {
            let review = &mut app.silence_review.composition;
            review.invalidate(Phase::Failed);
            review.error = Some(error.to_string());
            return false;
        }
    };
    app.silence_review.invalidate(Phase::Idle);
    let review = &mut app.silence_review.composition;
    review.invalidate(Phase::Idle);
    review.task = Some(task);
    review.stamp = Some(stamp);
    review.phase = Phase::Pending;
    review.expanded = true;
    ctx.request_repaint_after(Duration::from_millis(40));
    true
}

pub fn cancel(app: &mut EditorApp) -> bool {
    let review = &mut app.silence_review.composition;
    if review.phase != Phase::Pending {
        return false;
    }
    review.invalidate(Phase::Cancelled);
    true
}
pub fn close(app: &mut EditorApp) {
    let review = &mut app.silence_review.composition;
    review.expanded = false;
    if review.has_authority() {
        review.invalidate(Phase::Cancelled);
    }
}

fn report_valid(stamp: &Stamp, report: &engine::Report) -> bool {
    report.end == stamp.end
        && report.rendered_frames > 0
        && report.rendered_frames <= u64::from(SAMPLE_RATE) * 600
        && report.candidates.len() <= 10_000
        && !report.source_files.is_empty()
        && report.source_files.len() <= 128
        && report.source_files.iter().all(|file| file.current())
        && report.candidates.iter().all(|candidate| {
            candidate.cut.start >= Time::ZERO
                && candidate.cut.start < candidate.cut.end
                && candidate.cut.end <= report.end
        })
        && report
            .candidates
            .windows(2)
            .all(|pair| pair[0].cut.end <= pair[1].cut.start)
}

pub fn update(app: &mut EditorApp, ctx: &Context) {
    let stale = app
        .silence_review
        .composition
        .stamp
        .as_ref()
        .is_some_and(|stamp| !stamp.current(app));
    if stale {
        app.silence_review.composition.invalidate(Phase::Stale);
    }
    let review = &mut app.silence_review.composition;
    let Some(task) = &review.task else {
        return;
    };
    if !task.is_finished() {
        ctx.request_repaint_after(Duration::from_millis(40));
        return;
    }
    let result = task.status();
    review.task = None; // Finished-only Drop; no UI wait on a native call.
    if review.phase != Phase::Pending {
        return;
    }
    match result {
        engine::Status::Ready(report) => {
            if review
                .stamp
                .as_ref()
                .is_some_and(|stamp| report_valid(stamp, &report))
            {
                review.report = Some(report);
                review.phase = Phase::Ready;
            } else {
                review.invalidate(Phase::Stale);
            }
        }
        engine::Status::Failed(error) => {
            review.invalidate(Phase::Failed);
            review.error = Some(error.to_string());
        }
        engine::Status::Cancelled => review.invalidate(Phase::Cancelled),
        engine::Status::Pending => {
            review.invalidate(Phase::Failed);
            review.error = Some("analysis ended without a terminal report".into());
        }
    }
}

fn fresh(app: &EditorApp) -> bool {
    let review = &app.silence_review.composition;
    review.phase == Phase::Ready
        && review
            .stamp
            .as_ref()
            .is_some_and(|stamp| stamp.current(app))
        && review.report.is_some()
}

fn sources_current(app: &EditorApp) -> bool {
    app.silence_review
        .composition
        .report
        .as_ref()
        .is_some_and(|report| report.source_files.iter().all(|file| file.current()))
}
pub fn ranges(app: &EditorApp) -> Vec<Range<Time>> {
    if !fresh(app) {
        return vec![];
    }
    app.silence_review
        .composition
        .report
        .as_ref()
        .unwrap()
        .candidates
        .iter()
        .map(|candidate| candidate.cut.clone())
        .collect()
}
pub fn select(app: &mut EditorApp, index: usize) -> bool {
    if !fresh(app) {
        return false;
    }
    let Some(range) = app
        .silence_review
        .composition
        .report
        .as_ref()
        .and_then(|report| report.candidates.get(index))
        .map(|candidate| candidate.cut.clone())
    else {
        return false;
    };
    let review = &mut app.silence_review.composition;
    if review.selected == Some(index)
        && review.draft.as_ref() == Some(&range)
        && app.state.timeline.range == Some((range.start, range.end))
    {
        return false;
    }
    review.selected = Some(index);
    review.draft = Some(range.clone());
    review.reveal = Some(index);
    app.preview = None;
    app.player.pause();
    app.state.preview_time = None;
    app.state.timeline.range = Some((range.start, range.end));
    app.state.playhead = range.start;
    app.state.timeline.scroll_seconds = (range.start.as_seconds() - 0.5).max(0.0) as f32;
    true
}
pub fn target(app: &EditorApp, next: bool) -> Option<usize> {
    if !fresh(app) {
        return None;
    }
    let review = &app.silence_review.composition;
    let count = review.report.as_ref()?.candidates.len();
    match (review.selected, next) {
        (Some(index), true) => (index + 1 < count).then_some(index + 1),
        (Some(index), false) => index.checked_sub(1),
        (None, true) => (count > 0).then_some(0),
        (None, false) => None,
    }
}
pub fn bounds(app: &EditorApp) -> Option<Range<Time>> {
    if !fresh(app) {
        return None;
    }
    let review = &app.silence_review.composition;
    Some(
        review
            .report
            .as_ref()?
            .candidates
            .get(review.selected?)?
            .cut
            .clone(),
    )
}
pub fn adjust(app: &mut EditorApp, start: bool, value: Time) -> bool {
    let Some(bounds) = bounds(app) else {
        return false;
    };
    let Some(old) = app.silence_review.composition.draft.clone() else {
        return false;
    };
    if app.state.timeline.range != Some((old.start, old.end)) {
        return false;
    }
    let next = if start {
        value..old.end
    } else {
        old.start..value
    };
    if next == old || next.start >= next.end || next.start < bounds.start || next.end > bounds.end {
        return false;
    }
    app.state.timeline.range = Some((next.start, next.end));
    app.silence_review.composition.draft = Some(next);
    true
}
fn unlocked(timeline: &Timeline) -> bool {
    timeline.tracks.iter().all(|track| {
        track.clips.is_empty()
            || (!track.locked
                && track.clips.iter().all(|clip| {
                    if let ClipSource::Group(group) = &clip.source {
                        unlocked(&group.timeline)
                    } else {
                        true
                    }
                }))
    })
}
pub fn current_cut(app: &EditorApp) -> Result<Range<Time>, CutError> {
    if !fresh(app) {
        return Err(CutError::Stale);
    }
    let bounds = bounds(app).ok_or(CutError::Range)?;
    let range = app
        .silence_review
        .composition
        .draft
        .clone()
        .ok_or(CutError::Range)?;
    if range.start < bounds.start
        || range.end > bounds.end
        || i128::from(range.end.ticks()) - i128::from(range.start.ticks())
            < i128::from(ct_model::timeline::MIN_CLIP_DURATION.ticks())
        || app.state.timeline.range != Some((range.start, range.end))
    {
        return Err(CutError::Range);
    }
    if app.doc.editor.is_scope_locked() || !unlocked(&app.project().timeline) {
        return Err(CutError::Locked);
    }
    cuts::check_outside(&app.project().timeline, &range)?;
    Ok(range)
}
pub fn apply(app: &mut EditorApp) -> bool {
    if current_cut(app).is_err() {
        return false;
    }
    if !sources_current(app) {
        app.silence_review.composition.invalidate(Phase::Stale);
        return false;
    }
    app.finish_live_edit();
    let Ok(range) = current_cut(app) else {
        return false;
    };
    if !sources_current(app) {
        app.silence_review.composition.invalidate(Phase::Stale);
        return false;
    }
    if app
        .edit(&ct_i18n::tr("composition-silence-apply"), |project| {
            if !unlocked(&project.timeline) {
                return Err(ct_model::EditError::Locked);
            }
            cuts::check_outside(&project.timeline, &range)
                .map_err(|_| ct_model::EditError::Nothing)?;
            project
                .timeline
                .delete_range(range.start, range.end, None, true)
        })
        .is_none()
    {
        return false;
    }
    applied(app, range.start);
    true
}

fn applied(app: &mut EditorApp, start: Time) {
    app.preview = None;
    app.player.pause();
    app.state.preview_time = None;
    app.state.timeline.range = None;
    app.state.playhead = start;
    app.prune_selection();
    app.silence_review.composition.invalidate(Phase::Stale);
    app.silence_review.invalidate(Phase::Stale);
}

#[cfg(test)]
mod tests;
