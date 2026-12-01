//! Only an existing Custom replacement's two normalized hotspot coordinates.
use super::super::protocol::{Edit, EditResult, valid_cursor_hotspot};
use ct_model::{ClipId, EditError, Project, cursor_edit::CursorReplacement};

pub(super) fn set(
    project: &mut Project,
    id: ClipId,
    x_ppm: u64,
    y_ppm: u64,
) -> ct_model::EditResult<()> {
    if !valid_cursor_hotspot(x_ppm, y_ppm) {
        return Err(EditError::InvalidTime);
    }
    // Share exactly the declared source qualification of built-in/Original edits.
    // This neither opens the custom image nor validates unrelated cursor scalars.
    let saved = super::cursor_builtin::target(project, id)?;
    let Some(CursorReplacement::Custom { hotspot, .. }) = &mut saved.replacement else {
        return Err(EditError::UnsupportedGroup(
            "cursor hotspot requires an existing Custom replacement".into(),
        ));
    };
    let value = [x_ppm, y_ppm].map(|ppm| ppm as f32 / 1_000_000.0);
    for (saved, value) in hotspot.iter_mut().zip(value) {
        // Numeric equality retains saved -0 bits, even if the other axis changes.
        if *saved != value {
            *saved = value;
        }
    }
    Ok(())
}

pub(super) fn apply(project: &mut Project, edit: &Edit) -> ct_model::EditResult<EditResult> {
    let Edit::SetClipCursorHotspot {
        clip,
        cursor_hotspot_x_ppm,
        cursor_hotspot_y_ppm,
    } = edit
    else {
        unreachable!("cursor hotspot edit")
    };
    set(
        project,
        ClipId(clip.0),
        cursor_hotspot_x_ppm.0,
        cursor_hotspot_y_ppm.0,
    )?;
    Ok(EditResult::SetClipCursorHotspot { clip: *clip })
}

#[cfg(test)]
#[path = "cursor_hotspot/tests.rs"]
mod tests;
