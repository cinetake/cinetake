use crate::{app::EditorApp, ui};
use ct_model::{Clip, ClipId, ClipSource, matte::MatteMode};

pub(super) fn one_visual(app: &EditorApp) -> Option<(ClipId, &Clip)> {
    if app.state.selection.len() != 1 {
        return None;
    }
    crate::palette_commands::selected(app).find(|(_, clip)| clip.source.has_video())
}
pub(super) fn has_cursor(app: &EditorApp, clip: &Clip) -> bool {
    ui::cursor_effects::has_cursor_data(app, clip)
}
pub(super) fn cursor_edit_unlocked(app: &EditorApp) -> bool {
    !app.is_focused_scope_locked()
        && app.state.canvas.cursor_edit.is_some_and(|state| {
            app.project()
                .timeline
                .find(state.clip)
                .is_some_and(|at| !app.project().timeline.tracks[at.track].locked)
        })
}
pub(super) fn can_detach(clip: &Clip) -> bool {
    matches!(
        clip.source,
        ClipSource::Media {
            video_stream: Some(_),
            audio_stream: Some(_),
            ..
        }
    )
}
pub(super) fn detach_audio(app: &mut EditorApp) {
    let ids = crate::palette_commands::selected(app)
        .filter_map(|(id, clip)| can_detach(clip).then_some(id))
        .collect::<Vec<_>>();
    if let Some(audio) = app.edit("Separate audio", |p| {
        ids.iter()
            .map(|id| p.timeline.detach_audio(*id))
            .collect::<Result<Vec<_>, _>>()
    }) {
        app.set_selection(ids.into_iter().chain(audio).collect());
    }
}
pub(super) fn matte_mode(app: &mut EditorApp, mode: Option<MatteMode>) {
    let ids = crate::palette_commands::selected(app)
        .filter_map(|(id, clip)| clip.effects.matte.is_some().then_some(id))
        .collect::<Vec<_>>();
    app.edit("Matte mode", |p| {
        for id in ids {
            let at = p.timeline.find(id).ok_or(ct_model::EditError::NotFound)?;
            let matte = &mut p.timeline.tracks[at.track].clips[at.index].effects.matte;
            if let Some(mode) = mode {
                if let Some(matte) = matte {
                    matte.mode = mode;
                }
            } else {
                *matte = None;
            }
        }
        Ok(())
    });
}
