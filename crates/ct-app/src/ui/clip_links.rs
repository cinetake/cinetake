//! Explicit clip-link selection and commands share one model transaction.

use crate::app::EditorApp;
use ct_model::ClipId;

fn members(app: &EditorApp) -> Vec<ClipId> {
    app.project().timeline.edit_linked_ids(&app.state.selection)
}

fn unlocked(app: &EditorApp, ids: &[ClipId]) -> bool {
    ids.iter().all(|id| {
        app.project()
            .timeline
            .find(*id)
            .is_some_and(|at| !app.project().timeline.tracks[at.track].locked)
    })
}

pub fn can_link(app: &EditorApp) -> bool {
    let ids = members(app);
    can_link_ids(app, &ids)
}

pub(crate) fn can_link_ids(app: &EditorApp, ids: &[ClipId]) -> bool {
    if ids.len() < 2 || !unlocked(app, ids) {
        return false;
    }
    let first = app
        .project()
        .timeline
        .clip(ids[0])
        .and_then(|clip| clip.edit_link);
    first.is_none()
        || ids
            .iter()
            .any(|id| app.project().timeline.clip(*id).unwrap().edit_link != first)
}

pub fn can_unlink(app: &EditorApp) -> bool {
    let ids = members(app);
    can_unlink_ids(app, &ids)
}

pub(crate) fn can_unlink_ids(app: &EditorApp, ids: &[ClipId]) -> bool {
    unlocked(app, ids)
        && (ids.iter().any(|id| {
            app.project()
                .timeline
                .clip(*id)
                .is_some_and(|clip| clip.edit_link.is_some())
        }) || ids
            .iter()
            .any(|id| !app.project().timeline.linked_partners(&[*id]).is_empty())
            || ids.iter().any(|id| {
                app.project().timeline.clip(*id).is_some_and(|clip| {
                    !clip.auto_sync_disabled && (clip.link.is_some() || clip.sync_group.is_some())
                })
            }))
}

/// A context command uses the clicked clip unless it already belongs to selection.
pub fn context_enabled(app: &EditorApp, id: ClipId) -> [bool; 2] {
    if app.state.canvas.cursor_edit.is_some() {
        return [false; 2];
    }
    let ids = if app.state.selection.contains(&id) {
        members(app)
    } else {
        app.project().timeline.edit_linked_ids(&[id])
    };
    [can_link_ids(app, &ids), can_unlink_ids(app, &ids)]
}

pub fn link(app: &mut EditorApp) {
    let ids = members(app);
    app.edit(&ct_i18n::tr("clip-link"), |project| {
        project.timeline.link_clips(&ids)
    });
    sync_selection(app);
}

pub fn unlink(app: &mut EditorApp) {
    let ids = members(app);
    app.edit(&ct_i18n::tr("clip-unlink"), |project| {
        project.timeline.unlink_clips(&ids)
    });
}

pub fn select(app: &mut EditorApp, id: ClipId, toggle: bool) {
    let ids = app.project().timeline.edit_linked_ids(&[id]);
    let mut selection = app.state.selection.clone();
    if !toggle {
        selection = ids;
    } else if selection.contains(&id) {
        selection.retain(|selected| !ids.contains(selected));
    } else {
        for id in ids {
            if !selection.contains(&id) {
                selection.push(id);
            }
        }
    }
    app.set_selection(selection);
}

pub fn sync_selection(app: &mut EditorApp) {
    if app.state.canvas.cursor_edit.is_some() {
        return;
    }
    app.set_selection(members(app));
}
