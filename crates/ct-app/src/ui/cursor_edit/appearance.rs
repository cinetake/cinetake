use super::*;
use crate::ui::widgets::ComboBoxExt as _;
use ct_model::cursor_edit::{BuiltInCursor, CursorReplacement};

pub(super) fn show(ui: &mut Ui, app: &mut EditorApp, clip: &Clip) {
    let mut replacement = clip.cursor.replacement.clone();
    let selected = match &replacement {
        None => "cursor-image-original",
        Some(CursorReplacement::BuiltIn(BuiltInCursor::Arrow)) => "cursor-image-arrow",
        Some(CursorReplacement::BuiltIn(BuiltInCursor::Ring)) => "cursor-image-ring",
        Some(CursorReplacement::BuiltIn(BuiltInCursor::Crosshair)) => "cursor-image-crosshair",
        Some(CursorReplacement::Custom { .. }) => "cursor-image-custom",
    };
    ui.label(tr("cursor-image"));
    let combo = egui::ComboBox::from_id_salt("cursor-image-kind")
        .selected_text(tr(selected))
        .show_choices(ui, |ui| {
            ui.selectable_value(&mut replacement, None, tr("cursor-image-original"));
            for (shape, key) in [
                (BuiltInCursor::Arrow, "cursor-image-arrow"),
                (BuiltInCursor::Ring, "cursor-image-ring"),
                (BuiltInCursor::Crosshair, "cursor-image-crosshair"),
            ] {
                ui.selectable_value(
                    &mut replacement,
                    Some(CursorReplacement::BuiltIn(shape)),
                    tr(key),
                );
            }
        });
    accessible_name(&combo.response, &tr("cursor-image"));
    if ui.button(tr("cursor-image-choose")).clicked() {
        choose_image(app);
    }
    if replacement != clip.cursor.replacement {
        app.edit("Replace cursor image", |p| {
            let at = p
                .timeline
                .find(clip.id)
                .ok_or(ct_model::EditError::NotFound)?;
            p.timeline.tracks[at.track].clips[at.index]
                .cursor
                .replacement = replacement.clone();
            Ok(())
        });
    }
    if let Some(CursorReplacement::Custom { path, hotspot }) = &replacement {
        ui.label(path.file_name().unwrap_or_default().to_string_lossy());
        let mut value = *hotspot;
        let mut changed = false;
        for (axis, key) in ["cursor-hotspot-x", "cursor-hotspot-y"]
            .into_iter()
            .enumerate()
        {
            ui.horizontal(|ui| {
                let response = ui.add(
                    egui::DragValue::new(&mut value[axis])
                        .range(0.0..=1.0)
                        .speed(0.01)
                        .prefix(format!("{}: ", tr(key))),
                );
                accessible_name(&response, &tr(key));
                changed |= response.changed();
            });
        }
        if changed {
            app.edit_clip_live("Cursor hotspot", clip.id, |c| {
                if let Some(CursorReplacement::Custom { hotspot, .. }) = &mut c.cursor.replacement {
                    *hotspot = value;
                }
            });
        }
    }
    if let Some(replacement) = &replacement
        && app.scene_cache.cursor_assets.image(replacement).is_err()
    {
        ui.colored_label(crate::theme::brand::RECORD, tr("cursor-image-fallback"));
    }
}
