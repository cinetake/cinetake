//! Explicit timed-layout draft ownership; ordinary keys remain the render contract.
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ct_i18n::tr;
use ct_model::timed_layout::Preset;
use ct_model::{ClipId, ClipSource, EditError, MediaId, Project, Time};
use egui::Context;

use crate::EditorApp;
use crate::scoped_editor::EditorOwner;
use crate::timed_layout::{self as core, Request};
use crate::transcription_review::worker::SourceSnapshot;

mod panel;
mod preview;
pub use panel::show_window;
pub mod commands;

pub struct Review {
    pub(super) open: bool,
    pub(super) screen: Option<ClipId>,
    pub(super) camera: Option<ClipId>,
    pub(super) draft: Option<Draft>,
    pub(super) error: Option<String>,
    pub(super) stale: bool,
    pub(super) conflict: bool,
    pub(super) offer_screen_only: bool,
    transition: Arc<()>,
}

impl Default for Review {
    fn default() -> Self {
        Self {
            open: false,
            screen: None,
            camera: None,
            draft: None,
            error: None,
            stale: false,
            conflict: false,
            offer_screen_only: false,
            transition: Arc::new(()),
        }
    }
}

impl Review {
    pub fn is_open(&self) -> bool {
        self.open
    }
    pub fn has_draft(&self) -> bool {
        self.draft.is_some()
    }
    pub fn is_stale(&self) -> bool {
        self.stale
    }
    pub fn preview_ready(&self) -> bool {
        self.draft
            .as_ref()
            .and_then(|draft| draft.preview.as_ref())
            .is_some_and(preview::Preview::is_ready)
    }
}

pub(super) struct Draft {
    stamp: Stamp,
    pub(super) request: Request,
    pub(super) candidate: Option<Arc<Project>>,
    pub(super) selected: usize,
    pub(super) time: Time,
    preview: Option<preview::Preview>,
}

impl Draft {
    fn screen_only_fallback(&self) -> bool {
        self.stamp.missing_camera.is_some()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FileCheck {
    Both,
    MissingCamera,
    Detach,
}

struct MissingCamera {
    path: PathBuf,
    media: MediaId,
    generation: Option<u64>,
}

fn file_missing(path: &Path) -> bool {
    std::fs::metadata(path).is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
}

struct Stamp {
    document: u64,
    path: Option<PathBuf>,
    editor: EditorOwner,
    epoch: u64,
    revision: u64,
    scope: Vec<ClipId>,
    selection: Vec<ClipId>,
    transition: Arc<()>,
    original: Arc<Project>,
    root: Arc<Project>,
    files: Vec<(PathBuf, SourceSnapshot)>,
    generations: Vec<(MediaId, u64)>,
    missing_camera: Option<MissingCamera>,
}

impl Stamp {
    fn capture(
        app: &EditorApp,
        screen: ClipId,
        camera: ClipId,
        check: FileCheck,
    ) -> Result<Self, String> {
        if !pair_selected(app, screen, camera)
            || app.is_focused_scope_locked()
            || app.has_open_live_edit()
        {
            return Err(tr("timed-layout-stale"));
        }
        let mut files = Vec::new();
        let mut generations = Vec::new();
        let mut missing_camera = None;
        for id in [screen, camera] {
            let at = app
                .project()
                .timeline
                .find(id)
                .ok_or_else(|| tr("timed-layout-source"))?;
            let track = &app.project().timeline.tracks[at.track];
            if track.locked {
                return Err(tr("timed-layout-locked"));
            }
            if check == FileCheck::Detach {
                continue;
            }
            let ClipSource::Media {
                media,
                video_stream: Some(_),
                ..
            } = track.clips[at.index].source
            else {
                return Err(tr("timed-layout-source"));
            };
            let item = app
                .project()
                .media(media)
                .ok_or_else(|| tr("timed-layout-source"))?;
            if check == FileCheck::MissingCamera {
                if id == camera {
                    if !file_missing(&item.path) {
                        return Err(tr("timed-layout-stale"));
                    }
                    missing_camera = Some(MissingCamera {
                        path: item.path.clone(),
                        media,
                        generation: app.media.get(media).map(|entry| entry.generation()),
                    });
                    continue;
                }
                if track.hidden {
                    return Err(tr("timed-layout-source"));
                }
            }
            let entry = app
                .media
                .get(media)
                .ok_or_else(|| tr("timed-layout-source"))?;
            if entry.status != crate::media_library::EntryStatus::Ready
                || entry.path != item.path
                || entry.info.as_ref() != Some(&item.info)
            {
                return Err(tr("timed-layout-source"));
            }
            generations.push((media, entry.generation()));
            if !files.iter().any(|(path, _)| path == &item.path) {
                let file =
                    SourceSnapshot::capture(&item.path).map_err(|error| error.to_string())?;
                files.push((item.path.clone(), file));
            }
        }
        Ok(Self {
            document: app.doc.instance_id(),
            path: app.doc.path.clone(),
            editor: app.doc.editor.owner(),
            epoch: app.doc.editor.identity_epoch(),
            revision: app.doc.editor.revision(),
            scope: app.doc.editor.path().to_vec(),
            selection: app.state.selection.clone(),
            transition: Arc::clone(&app.timed_layout_review.transition),
            original: Arc::new(app.project().clone()),
            root: Arc::new(app.root_project().clone()),
            files,
            generations,
            missing_camera,
        })
    }

    fn current(&self, app: &EditorApp) -> bool {
        !app.is_focused_scope_locked()
            && !app.has_open_live_edit()
            && self.document == app.doc.instance_id()
            && self.path == app.doc.path
            && self.editor == app.doc.editor.owner()
            && self.epoch == app.doc.editor.identity_epoch()
            && self.revision == app.doc.editor.revision()
            && self.scope == app.doc.editor.path()
            && self.selection == app.state.selection
            && Arc::ptr_eq(&self.transition, &app.timed_layout_review.transition)
            && self.original.as_ref() == app.project()
            && self.root.as_ref() == app.root_project()
            && self
                .files
                .iter()
                .all(|(path, observation)| observation.matches(path))
            && self.generations.iter().all(|(id, generation)| {
                app.media.get(*id).is_some_and(|entry| {
                    entry.status == crate::media_library::EntryStatus::Ready
                        && entry.generation() == *generation
                })
            })
            && self.missing_camera.as_ref().is_none_or(|missing| {
                file_missing(&missing.path)
                    && app.media.get(missing.media).map(|entry| entry.generation())
                        == missing.generation
            })
    }
}

fn core_error(error: core::Error) -> String {
    tr(match error {
        core::Error::MissingVisual => "timed-layout-source",
        core::Error::SameClip => "timed-layout-error-same",
        core::Error::Locked => "timed-layout-locked",
        core::Error::LayerOrder => "timed-layout-error-order",
        core::Error::NoOverlap => "timed-layout-error-overlap",
        core::Error::InvalidRange => "timed-layout-error-range",
        core::Error::InvalidOptions => "timed-layout-error-options",
        core::Error::ManualAnimation => "timed-layout-error-animation",
        core::Error::StaleRecipe => "timed-layout-error-recipe",
    })
}

fn pair_selected(app: &EditorApp, screen: ClipId, camera: ClipId) -> bool {
    screen != camera
        && app.state.selection.len() == 2
        && app.state.selection.contains(&screen)
        && app.state.selection.contains(&camera)
}

pub fn can_open(app: &EditorApp) -> bool {
    let [a, b] = app.state.selection.as_slice() else {
        return false;
    };
    a != b
        && [a, b].into_iter().all(|id| {
            app.project().timeline.clip(*id).is_some_and(|clip| {
                matches!(
                    clip.source,
                    ClipSource::Media {
                        video_stream: Some(_),
                        ..
                    }
                )
            })
        })
}

pub fn open(app: &mut EditorApp) {
    if can_open(app) {
        app.timed_layout_review = Review {
            open: true,
            ..Default::default()
        };
    }
}

pub fn close(app: &mut EditorApp) {
    app.timed_layout_review = Review::default();
}

pub fn selection_changed(app: &mut EditorApp) {
    let review = &mut app.timed_layout_review;
    review.transition = Arc::new(());
    if review.open {
        review.offer_screen_only = false;
        review.stale = true;
        if let Some(draft) = &mut review.draft {
            draft.preview = None;
        }
    }
}

pub fn update(app: &mut EditorApp) {
    if app
        .timed_layout_review
        .draft
        .as_ref()
        .is_some_and(|draft| !draft.stamp.current(app))
    {
        app.timed_layout_review.stale = true;
        if let Some(draft) = &mut app.timed_layout_review.draft {
            draft.preview = None;
        }
    }
}

pub(super) fn review_pair(app: &mut EditorApp, screen_only: bool) {
    let (Some(screen), Some(camera)) = (
        app.timed_layout_review.screen,
        app.timed_layout_review.camera,
    ) else {
        return;
    };
    let result = (|| {
        let saved = core::reopen(app.project(), screen, camera).map_err(core_error)?;
        let missing = saved.is_some()
            && app
                .project()
                .timeline
                .clip(camera)
                .and_then(|clip| clip.source.media_id())
                .and_then(|media| app.project().media(media))
                .is_some_and(|item| file_missing(&item.path));
        if screen_only && !missing {
            return Err(tr("timed-layout-stale"));
        }
        let check = if missing {
            FileCheck::MissingCamera
        } else {
            FileCheck::Both
        };
        let stamp = Stamp::capture(app, screen, camera, check)?;
        if missing && !screen_only {
            return Ok(None);
        }
        let mut request = saved
            .map_or_else(|| core::new_request(app.project(), screen, camera), Ok)
            .map_err(core_error)?;
        if screen_only {
            for segment in &mut request.sequence.segments {
                segment.preset = Preset::ScreenOnly;
            }
        }
        let candidate = core::prepare(app.project(), &request).map_err(core_error)?;
        let time = request.begin;
        Ok(Some(Draft {
            stamp,
            request,
            candidate: Some(Arc::new(candidate.project)),
            selected: 0,
            time,
            preview: None,
        }))
    })();
    let existing_recipe = [screen, camera].iter().any(|id| {
        app.project()
            .timeline
            .clip(*id)
            .is_some_and(|c| c.timed_layout.is_some())
    });
    let review = &mut app.timed_layout_review;
    review.draft = None;
    review.stale = false;
    review.conflict = false;
    review.offer_screen_only = false;
    match result {
        Ok(Some(draft)) => {
            review.draft = Some(draft);
            review.error = None;
        }
        Ok(None) => {
            review.offer_screen_only = true;
            review.error = None;
        }
        Err(error) => {
            review.conflict = existing_recipe;
            review.error = Some(error);
        }
    }
}

pub(super) fn rebuild(review: &mut Review) {
    let Some(draft) = &mut review.draft else {
        return;
    };
    draft.preview = None;
    match core::prepare(&draft.stamp.original, &draft.request) {
        Ok(value) => {
            draft.candidate = Some(Arc::new(value.project));
            review.error = None;
        }
        Err(error) => {
            draft.candidate = None;
            review.error = Some(core_error(error));
        }
    }
}

pub fn can_apply(app: &EditorApp) -> bool {
    !app.timed_layout_review.stale
        && app
            .timed_layout_review
            .draft
            .as_ref()
            .is_some_and(|draft| draft.candidate.is_some() && draft.stamp.current(app))
}

pub fn apply(app: &mut EditorApp) -> bool {
    if !can_apply(app) {
        return false;
    }
    let Some(mut draft) = app.timed_layout_review.draft.take() else {
        return false;
    };
    draft.preview = None;
    if draft.candidate.as_deref() == Some(draft.stamp.original.as_ref()) {
        if draft.screen_only_fallback() {
            close(app);
        } else {
            app.timed_layout_review.draft = Some(draft);
        }
        return true;
    }
    app.finish_live_edit();
    if !draft.stamp.current(app) {
        app.timed_layout_review.stale = true;
        app.timed_layout_review.draft = Some(draft);
        return false;
    }
    let mut error = None;
    let result = app
        .doc
        .editor
        .apply_edit(&tr("timed-layout-title"), |project| {
            if project != draft.stamp.original.as_ref() {
                return Err(EditError::Nothing);
            }
            let fresh = core::prepare(project, &draft.request).map_err(|e| {
                error = Some(core_error(e));
                EditError::Nothing
            })?;
            if Some(&fresh.project) != draft.candidate.as_deref() {
                return Err(EditError::Nothing);
            }
            core::apply(project, &draft.request).map_err(|e| {
                error = Some(core_error(e));
                EditError::Nothing
            })
        });
    match result {
        Ok(_) => {
            crate::transcription_review::source_changed(app);
            crate::alignment_review::selection_changed(app);
            if draft.screen_only_fallback() {
                close(app);
            } else {
                review_pair(app, false);
            }
            true
        }
        Err(_) => {
            app.timed_layout_review.error = Some(error.unwrap_or_else(|| tr("timed-layout-stale")));
            app.timed_layout_review.draft = Some(draft);
            false
        }
    }
}

pub(super) fn detach(app: &mut EditorApp) {
    let (Some(screen), Some(camera)) = (
        app.timed_layout_review.screen,
        app.timed_layout_review.camera,
    ) else {
        return;
    };
    let Ok(stamp) = Stamp::capture(app, screen, camera, FileCheck::Detach) else {
        return;
    };
    app.finish_live_edit();
    if !stamp.current(app) {
        return;
    }
    let mut error = None;
    let result = app
        .doc
        .editor
        .apply_edit(&tr("timed-layout-detach"), |project| {
            if project != stamp.original.as_ref() {
                return Err(EditError::Nothing);
            }
            core::detach(project, screen, camera).map_err(|e| {
                error = Some(core_error(e));
                EditError::Nothing
            })
        });
    match result {
        Ok(_) => {
            app.timed_layout_review.draft = None;
            app.timed_layout_review.conflict = false;
            app.timed_layout_review.offer_screen_only = false;
            app.timed_layout_review.error = None;
        }
        Err(_) => {
            app.timed_layout_review.error = error;
        }
    }
}

pub(super) fn activate_preview(app: &mut EditorApp, ctx: &Context) {
    if !can_apply(app) {
        return;
    }
    app.player.pause();
    let Some(draft) = &mut app.timed_layout_review.draft else {
        return;
    };
    let Some(project) = &draft.candidate else {
        return;
    };
    draft.preview = Some(preview::Preview::new(
        Arc::clone(project),
        draft.screen_only_fallback().then_some(draft.request.camera),
        draft.time,
        ctx,
        app.canvas_renderer.as_ref(),
    ));
}
