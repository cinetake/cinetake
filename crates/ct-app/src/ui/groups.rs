//! Group tabs keep local navigation state while every edit uses the root history.

use std::collections::BTreeMap;

use ct_i18n::tr;
use ct_model::{ClipId, ClipSource, Time};
use egui::{AtomExt as _, Button, RichText, Ui};
use egui_phosphor::regular as icon;

use crate::actions::Action;
use crate::app::EditorApp;
use crate::ui::{canvas::CanvasState, speed::SpeedUiState, timeline::TimelineState};
pub mod commands;

#[derive(Default)]
pub struct GroupTabs {
    active: Vec<ClipId>,
    tabs: Vec<Vec<ClipId>>,
    views: BTreeMap<Vec<ClipId>, LocalView>,
}

impl GroupTabs {
    pub(crate) fn range_after_history(&mut self, step: Option<u64>, redone: bool) {
        for view in self.views.values_mut() {
            if let Some(range) = view.speed.range_for_history(step, redone) {
                view.timeline.range = Some(range);
            }
        }
    }
}

#[derive(Default)]
struct LocalView {
    playhead: Time,
    selection: Vec<ClipId>,
    focused_track: usize,
    timeline: TimelineState,
    canvas: CanvasState,
    speed: SpeedUiState,
}

pub fn selected(app: &EditorApp) -> Option<ClipId> {
    let [id] = app.state.selection.as_slice() else {
        return None;
    };
    app.project()
        .timeline
        .clip(*id)
        .filter(|c| matches!(c.source, ClipSource::Group(_)))
        .map(|c| c.id)
}

pub fn group_selection(app: &mut EditorApp) {
    if app.doc.editor.path().len() >= ct_model::timeline::MAX_GROUP_DEPTH {
        app.notify(tr("group-depth-limit"), true);
        return;
    }
    let ids = app.state.selection.clone();
    let name = tr("group-default-name");
    if let Some(id) = app.edit("Group clips", |p| {
        let id = p.timeline.group_clips(&ids)?;
        let at = p.timeline.find(id).expect("new group");
        p.timeline.tracks[at.track].clips[at.index].name = Some(name);
        Ok(id)
    }) {
        app.set_selection(vec![id]);
        app.state.timeline.range = None;
        if let Some(at) = app.project().timeline.find(id) {
            app.state.focused_track = at.track;
        }
    }
}

pub fn ungroup_selection(app: &mut EditorApp) {
    if let Some(id) = selected(app)
        && let Some(ids) = app.edit("Ungroup", |p| p.timeline.ungroup_clip(id))
    {
        app.set_selection(ids);
        sync(app);
    }
}

pub fn open(app: &mut EditorApp, id: ClipId) {
    if app
        .project()
        .timeline
        .clip(id)
        .is_some_and(|c| matches!(c.source, ClipSource::Group(_)))
    {
        let mut path = app.doc.editor.path().to_vec();
        path.push(id);
        navigate(app, path);
    }
}

/// Tab switches finish typing gestures, pause playback and keep the previous tab's
/// local selection/range/zoom. A model-editing drag must finish before navigation.
pub fn navigate(app: &mut EditorApp, path: Vec<ClipId>) {
    if app.is_dragging_edit()
        || app.doc.editor.path() == path
        || app.root_project().timeline.at_path(&path).is_none()
    {
        return;
    }
    crate::ui::audio_stream::selection_changed(app);
    crate::transcription_review::selection_changed(app);
    crate::silence_review::selection_changed(app);
    crate::alignment_review::selection_changed(app);
    crate::timed_layout_review::selection_changed(app);
    crate::screenshot_tutorial::selection_changed(app);
    crate::custom_color::selection_changed(app);
    crate::training_review::selection_changed(app);
    crate::training_review::selection_changed(app);
    app.finish_live_edit();
    app.doc.editor.focus(path);
    sync(app);
}

/// History may delete an open group. The editor prunes its path; discard invalid
/// tabs and restore the nearest surviving parent without adding a history step.
pub fn sync(app: &mut EditorApp) {
    let valid: Vec<_> = app
        .state
        .groups
        .tabs
        .iter()
        .filter(|path| app.root_project().timeline.at_path(path).is_some())
        .cloned()
        .collect();
    app.state.groups.tabs = valid;
    let path = app.doc.editor.path().to_vec();
    if app.state.groups.active == path {
        return;
    }
    // Revoke before saving/restoring LocalViews, even for equal local clip IDs.
    crate::ui::audio_stream::selection_changed(app);
    crate::transcription_review::selection_changed(app);
    crate::silence_review::selection_changed(app);
    crate::alignment_review::selection_changed(app);
    crate::timed_layout_review::selection_changed(app);
    crate::screenshot_tutorial::selection_changed(app);
    crate::custom_color::selection_changed(app);
    crate::training_review::selection_changed(app);
    crate::training_review::selection_changed(app);
    app.state.markers = Default::default();
    app.player.pause();
    app.preview = None;
    app.state.preview_time = None;
    app.state.timeline.cancel_range_drag();
    app.state.timeline.captions.cancel_reveal();
    let old_path = std::mem::replace(&mut app.state.groups.active, path.clone());
    // Snapping and looping apply to every tab, unlike each tab's view.
    let looping = app.state.timeline.loop_playback;
    let old_view = LocalView {
        playhead: app.state.playhead,
        selection: std::mem::take(&mut app.state.selection),
        focused_track: app.state.focused_track,
        timeline: std::mem::take(&mut app.state.timeline),
        canvas: std::mem::take(&mut app.state.canvas),
        speed: std::mem::take(&mut app.state.speed),
    };
    app.state.groups.views.insert(old_path, old_view);
    let mut view = app.state.groups.views.remove(&path).unwrap_or_else(|| {
        let mut view = LocalView::default();
        view.timeline.request_fit();
        view
    });
    view.selection
        .retain(|id| app.project().timeline.clip(*id).is_some());
    app.state.playhead = view.playhead.min(app.project().timeline.end());
    app.set_selection(view.selection);
    app.state.focused_track = view
        .focused_track
        .min(app.project().timeline.tracks.len().saturating_sub(1));
    app.state.timeline = view.timeline;
    app.state.timeline.snapping = app.settings.snapping;
    app.state.timeline.loop_playback = looping;
    app.state.timeline.cancel_range_drag();
    app.state.timeline.captions.cancel_reveal();
    app.state.canvas = view.canvas;
    app.state.speed = view.speed;
    app.state.zoom = Default::default();
    let camera_mode = app.state.camera.composition;
    app.state.camera = Default::default();
    app.state.camera.composition = camera_mode;
    app.scene_cache = Default::default();
    if !path.is_empty() && !app.state.groups.tabs.contains(&path) {
        app.state.groups.tabs.push(path);
    }
}

fn label(app: &EditorApp, path: &[ClipId]) -> String {
    let Some((&id, parent)) = path.split_last() else {
        return tr("group-main-timeline");
    };
    app.root_project()
        .timeline
        .at_path(parent)
        .and_then(|t| t.clip(id))
        .and_then(|c| c.name.clone())
        .unwrap_or_else(|| tr("group-default-name"))
}

/// A group has a source-local clock. Resolve it through each wrapper to find the
/// corresponding complete-project frame; outside a trimmed wrapper clamp to it.
pub fn root_time(app: &EditorApp, mut time: Time) -> Time {
    let path = app.doc.editor.path();
    for depth in (0..path.len()).rev() {
        if let Some(clip) = app
            .root_project()
            .timeline
            .at_path(&path[..depth])
            .and_then(|t| t.clip(path[depth]))
        {
            time = clip
                .timeline_time(time)
                .unwrap_or(clip.start)
                .clamp(clip.start, clip.end() - Time(1));
        }
    }
    time
}

pub fn show(ui: &mut Ui, app: &mut EditorApp) {
    sync(app);
    if app.state.groups.tabs.is_empty() {
        return;
    }
    let active = app.doc.editor.path().to_vec();
    let mut paths = vec![Vec::new()];
    paths.extend(app.state.groups.tabs.clone());
    let mut navigate_to = None;
    let mut close = None;
    let mut needs_cjk = false;
    egui::ScrollArea::horizontal()
        .id_salt("group_tabs")
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                for path in paths {
                    ui.push_id(&path, |ui| {
                        let name = label(app, &path);
                        let name_id = ui.id().with("group_tab_name");
                        let response =
                            Button::selectable(path == active, name.as_str().atom_id(name_id))
                                .atom_ui(ui);
                        needs_cjk |= response
                            .rect(name_id)
                            .is_some_and(|rect| ui.is_rect_visible(rect))
                            && app.fonts.needs_cjk_for_text(&name);
                        crate::ui::widgets::accessible_name(
                            &response,
                            &ct_i18n::tr!("group-tab", name = name.clone()),
                        );
                        if response.clicked() {
                            navigate_to = Some(path.clone());
                        }
                        if !path.is_empty() {
                            let response = crate::ui::widgets::icon_button(
                                ui,
                                icon::X,
                                &ct_i18n::tr!("group-close-tab", name = name),
                                !app.is_dragging_edit(),
                            );
                            if response.clicked() {
                                close = Some(path.clone());
                            }
                        }
                    });
                }
            });
        });
    if !active.is_empty() {
        ui.horizontal_wrapped(|ui| {
            for depth in 0..=active.len() {
                if depth > 0 {
                    ui.label("›");
                }
                let path = &active[..depth];
                let name = label(app, path);
                let name_id = ui.id().with(("group_breadcrumb_name", depth));
                let response = Button::new(name.as_str().atom_id(name_id))
                    .small()
                    .atom_ui(ui);
                needs_cjk |= response
                    .rect(name_id)
                    .is_some_and(|rect| ui.is_rect_visible(rect))
                    && app.fonts.needs_cjk_for_text(&name);
                if response.clicked() {
                    navigate_to = Some(path.to_vec());
                }
            }
            ui.separator();
            ui.label(
                RichText::new(ct_i18n::tr!(
                    "group-local-time",
                    time = app.state.playhead.timecode(app.frame_rate())
                ))
                .monospace(),
            );
        });
    }
    if needs_cjk {
        app.fonts
            .ensure_cjk(ui.ctx(), app.settings.effective_language());
    }
    if let Some(path) = close {
        commands::close(app, path);
    }
    if let Some(path) = navigate_to {
        navigate(app, path);
    }
    ui.separator();
}

pub fn properties(ui: &mut Ui, app: &mut EditorApp, clip: &ct_model::Clip) {
    if !matches!(clip.source, ClipSource::Group(_)) {
        return;
    }
    let mut name = clip
        .name
        .clone()
        .unwrap_or_else(|| tr("group-default-name"));
    ui.label(tr("group-name"));
    let editable = !app.is_focused_scope_locked()
        && app
            .project()
            .timeline
            .find(clip.id)
            .is_some_and(|at| !app.project().timeline.tracks[at.track].locked);
    let response = ui.add_enabled(editable, egui::TextEdit::singleline(&mut name));
    crate::ui::widgets::accessible_name(&response, &tr("group-name"));
    if ui.is_rect_visible(response.rect) && app.fonts.needs_cjk_for_text(&name) {
        app.fonts
            .ensure_cjk(ui.ctx(), app.settings.effective_language());
    }
    if response.changed() {
        app.edit_clip_live("Rename group", clip.id, |c| c.name = Some(name));
    }
    if ui.button(Action::OpenGroup.label()).clicked() {
        app.state.run(Action::OpenGroup);
    }
}

#[cfg(test)]
mod tests;
