//! Ownership of the canvas while the selected clip's freeze region is edited.
use crate::app::EditorApp;
use crate::ui::{canvas, canvas::CanvasMode, visual_fx::FxKind};
use ct_model::{ClipId, Time};

/// Whether opening this editor again would leave its visible owner unchanged.
pub fn owns_canvas(app: &EditorApp, id: ClipId) -> bool {
    app.state.canvas.region_edit == Some(id)
        && app.state.canvas.mode == CanvasMode::Select
        && app.state.canvas.cursor_edit.is_none()
        && app.state.canvas.motion_edit.is_none()
        && app.preview.is_none()
        && !app.player.is_playing()
        && app
            .project()
            .timeline
            .clip(id)
            .is_some_and(|clip| clip.effects.freeze.is_some() && clip.contains(app.shown_time()))
}

/// Opens the region at a visible clip time without changing the project or history.
pub fn begin_edit(app: &mut EditorApp, id: ClipId) {
    let Some(at) = app.project().timeline.find(id) else {
        return;
    };
    let track = &app.project().timeline.tracks[at.track];
    let clip = &track.clips[at.index];
    if app.is_focused_scope_locked()
        || track.locked
        || !FxKind::FreezeRegion.applies_to(clip)
        || clip.effects.freeze.is_none()
        || clip.duration <= Time::ZERO
    {
        return;
    }
    let time = app.state.playhead.clamp(clip.start, clip.end() - Time(1));
    canvas::set_mode(app, CanvasMode::Select);
    app.player.pause();
    app.preview = None;
    app.state.preview_time = None;
    app.state.playhead = time;
    app.player.seek(time);
    app.state.canvas.region_edit = Some(id);
}
