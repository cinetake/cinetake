//! Cursor source-time point selection and non-destructive edit commands.

use super::widgets::accessible_name;
use crate::app::EditorApp;
use ct_i18n::tr;
use ct_model::cursor::{CursorSample, CursorTrack};
use ct_model::{Clip, ClipId, MediaId, Time};
use egui::Ui;
use std::path::PathBuf;
use std::sync::Arc;

mod appearance;
mod canvas;
pub use canvas::overlay;

#[derive(Debug, Clone, Copy)]
pub struct CursorEdit {
    pub clip: ClipId,
    pub selected: Time,
    pub anchor: Option<Time>,
}

fn editable(app: &EditorApp, id: ClipId) -> bool {
    app.project()
        .timeline
        .find(id)
        .is_some_and(|at| !app.project().timeline.tracks[at.track].locked)
}

fn source(app: &EditorApp, clip: &Clip) -> Option<(MediaId, PathBuf)> {
    let media = clip.source.media_id()?;
    Some((media, app.project().cursor_path(clip)?.to_path_buf()))
}

fn points(app: &mut EditorApp, clip: &Clip) -> Option<Arc<Vec<CursorSample>>> {
    let (media, path) = source(app, clip)?;
    app.scene_cache
        .cursor_control_points(clip.id, media, &path, &clip.cursor.path)
}

fn original(app: &mut EditorApp, clip: &Clip) -> Option<Arc<CursorTrack>> {
    let (media, path) = source(app, clip)?;
    app.scene_cache.cursor_track(media, &path)
}

pub fn open(app: &mut EditorApp, id: ClipId) {
    if !editable(app, id) {
        app.notify_edit_error(&ct_model::EditError::Locked);
        return;
    }
    let Some(clip) = app.project().timeline.clip(id).cloned() else {
        return;
    };
    let Some(points) = points(app, &clip) else {
        app.notify(tr("cursor-edit-unavailable"), true);
        return;
    };
    let time = ct_engine::composition::source_time(app.project(), &clip, app.shown_time());
    let selected = points
        .iter()
        .min_by_key(|p| p.t.ticks().abs_diff(time.ticks()))
        .map_or(time, |p| p.t);
    app.finish_live_edit();
    super::canvas::set_mode(app, super::canvas::CanvasMode::Select);
    app.player.pause();
    app.preview = None;
    app.set_selection(vec![id]);
    app.state.canvas.motion_edit = None;
    app.state.canvas.region_edit = None;
    app.state.canvas.cursor_edit = Some(CursorEdit {
        clip: id,
        selected,
        anchor: None,
    });
}

pub fn open_selected(app: &mut EditorApp) {
    if let [id] = app.state.selection.as_slice() {
        open(app, *id);
    }
}

pub fn set_replacement(
    app: &mut EditorApp,
    replacement: Option<ct_model::cursor_edit::CursorReplacement>,
) {
    let ids = app
        .state
        .selection
        .iter()
        .copied()
        .filter(|id| {
            editable(app, *id)
                && app
                    .project()
                    .timeline
                    .clip(*id)
                    .is_some_and(|clip| super::cursor_effects::has_cursor_data(app, clip))
        })
        .collect::<Vec<_>>();
    if ids.is_empty() {
        app.notify(tr("cursor-select-recording"), false);
        return;
    }
    app.edit("Replace cursor image", |p| {
        for id in ids {
            let at = p.timeline.find(id).ok_or(ct_model::EditError::NotFound)?;
            p.timeline.tracks[at.track].clips[at.index]
                .cursor
                .replacement = replacement.clone();
        }
        Ok(())
    });
}

pub fn choose_image(app: &mut EditorApp) {
    app.finish_live_edit();
    if let Some(path) = rfd::FileDialog::new()
        .add_filter(
            tr("cursor-image-files"),
            &["png", "webp", "bmp", "jpg", "jpeg", "tif", "tiff"],
        )
        .pick_file()
    {
        set_replacement(
            app,
            Some(ct_model::cursor_edit::CursorReplacement::Custom {
                path,
                hotspot: [0.0, 0.0],
            }),
        );
    }
}

pub fn delete_selected(app: &mut EditorApp) {
    let Some(mut state) = app.state.canvas.cursor_edit else {
        return;
    };
    if !editable(app, state.clip) {
        return;
    }
    let Some(clip) = app.project().timeline.clip(state.clip).cloned() else {
        return;
    };
    let Some(points) = points(app, &clip).filter(|points| points.len() > 1) else {
        return;
    };
    point_change(app, state.clip, state.selected, None, false);
    if let Some(next) = points.iter().find(|point| point.t != state.selected) {
        state.selected = next.t;
    }
    app.state.canvas.cursor_edit = Some(state);
}

pub fn start_segment(app: &mut EditorApp) {
    if !app
        .state
        .canvas
        .cursor_edit
        .is_some_and(|state| editable(app, state.clip))
    {
        return;
    }
    if let Some(state) = &mut app.state.canvas.cursor_edit {
        state.anchor = Some(state.selected);
    }
}

pub fn straighten_selected(app: &mut EditorApp) {
    let Some(state) = app.state.canvas.cursor_edit else {
        return;
    };
    if let Some(anchor) = state.anchor.filter(|time| *time != state.selected) {
        straighten(
            app,
            state.clip,
            anchor.min(state.selected),
            anchor.max(state.selected),
        );
    }
}

fn straighten(app: &mut EditorApp, id: ClipId, start: Time, end: Time) {
    if !editable(app, id) {
        return;
    }
    let Some(clip) = app.project().timeline.clip(id).cloned() else {
        return;
    };
    let Some(raw) = original(app, &clip) else {
        return;
    };
    let mut edits = clip.cursor.path;
    if edits.straighten(&raw, start, end).is_err() {
        app.notify(tr("cursor-edit-limit"), true);
        return;
    }
    app.edit("Straighten cursor path", |p| {
        let at = p.timeline.find(id).ok_or(ct_model::EditError::NotFound)?;
        p.timeline.tracks[at.track].clips[at.index].cursor.path = edits;
        Ok(())
    });
}

pub fn reset_path(app: &mut EditorApp, id: ClipId) {
    if !editable(app, id) {
        return;
    }
    app.edit("Reset cursor path", |p| {
        let at = p.timeline.find(id).ok_or(ct_model::EditError::NotFound)?;
        p.timeline.tracks[at.track].clips[at.index].cursor.path = Default::default();
        Ok(())
    });
}

fn point_change(
    app: &mut EditorApp,
    id: ClipId,
    time: Time,
    position: Option<[f32; 2]>,
    live: bool,
) {
    if !editable(app, id) {
        return;
    }
    let mut edits = app.project().timeline.clip(id).unwrap().cursor.path.clone();
    if edits.set_point(time, position).is_err() {
        app.notify(tr("cursor-edit-limit"), true);
        return;
    }
    if live {
        app.edit_clip_live("Move cursor point", id, |clip| clip.cursor.path = edits);
    } else {
        app.edit("Edit cursor path", |p| {
            let at = p.timeline.find(id).ok_or(ct_model::EditError::NotFound)?;
            p.timeline.tracks[at.track].clips[at.index].cursor.path = edits;
            Ok(())
        });
    }
}

pub fn controls(ui: &mut Ui, app: &mut EditorApp, clip: &Clip) {
    if !editable(app, clip.id) {
        ui.label(tr("edit-error-locked"));
        return;
    }
    appearance::show(ui, app, clip);
    ui.separator();
    let active = app
        .state
        .canvas
        .cursor_edit
        .is_some_and(|edit| edit.clip == clip.id);
    if !active {
        if ui.button(tr("cursor-edit-path")).clicked() {
            open(app, clip.id);
        }
        return;
    }
    if ui.button(tr("cursor-edit-done")).clicked() {
        app.finish_live_edit();
        app.state.canvas.cursor_edit = None;
        return;
    }
    ui.label(tr("cursor-edit-hint"));
    let Some(points) = points(app, clip) else {
        return;
    };
    let mut state = app.state.canvas.cursor_edit.unwrap();
    let selected = points
        .iter()
        .find(|point| point.t == state.selected)
        .copied();
    egui::ScrollArea::vertical()
        .id_salt("cursor-point-list")
        .max_height(115.0)
        .show_rows(ui, 22.0, points.len(), |ui, range| {
            for index in range {
                let point = points[index];
                let label = ct_i18n::tr!(
                    "cursor-point-row",
                    time = format!("{:.3}", point.t.as_seconds())
                );
                if ui
                    .selectable_label(point.t == state.selected, label)
                    .clicked()
                {
                    state.selected = point.t;
                }
            }
        });
    if let Some(point) = selected
        && let Some(raw) = original(app, clip)
    {
        let mut position = [point.x, point.y];
        let mut changed = false;
        for (axis, key) in ["cursor-point-x", "cursor-point-y"].into_iter().enumerate() {
            ui.horizontal(|ui| {
                let response = ui.add(
                    egui::DragValue::new(&mut position[axis])
                        .range(0.0..=raw.size[axis] as f32)
                        .clamp_existing_to_range(false)
                        .speed(1.0)
                        .prefix(format!("{}: ", tr(key))),
                );
                accessible_name(&response, &tr(key));
                changed |= response.changed();
            });
        }
        if changed {
            point_change(
                app,
                clip.id,
                point.t,
                Some([
                    (position[0] / raw.size[0].max(1) as f32).clamp(0.0, 1.0),
                    (position[1] / raw.size[1].max(1) as f32).clamp(0.0, 1.0),
                ]),
                true,
            );
        }
        if ui
            .add_enabled(
                points.len() > 1,
                egui::Button::new(tr("cursor-delete-point")),
            )
            .clicked()
        {
            point_change(app, clip.id, state.selected, None, false);
            state.selected = points.iter().find(|p| p.t != state.selected).unwrap().t;
        }
        if ui.button(tr("cursor-segment-start")).clicked() {
            state.anchor = Some(state.selected);
        }
        if ui
            .add_enabled(
                state.anchor.is_some_and(|time| time != state.selected),
                egui::Button::new(tr("cursor-straighten")),
            )
            .clicked()
        {
            let anchor = state.anchor.unwrap();
            let start = anchor.min(state.selected);
            let end = anchor.max(state.selected);
            straighten(app, clip.id, start, end);
        }
    }
    if ui
        .add_enabled(
            !clip.cursor.path.is_empty(),
            egui::Button::new(tr("cursor-reset-path")),
        )
        .clicked()
    {
        reset_path(app, clip.id);
    }
    app.state.canvas.cursor_edit = Some(state);
}
