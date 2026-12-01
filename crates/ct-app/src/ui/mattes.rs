//! Matte source and coverage mode for the selected visual clip.

use crate::app::EditorApp;
use crate::ui::widgets::ComboBoxExt as _;
use ct_i18n::tr;
use ct_model::{
    Clip, EditError,
    matte::{Matte, MatteMode, MatteSource},
};
use egui::{ComboBox, Ui};

pub fn request_open(ctx: &egui::Context, clip: ct_model::ClipId) {
    ctx.data_mut(|data| data.insert_temp(egui::Id::new("open_matte_properties"), clip));
}

pub fn show(ui: &mut Ui, app: &mut EditorApp, clip: &Clip) {
    if !clip.source.has_video() {
        return;
    }
    let open = ui.ctx().data_mut(|data| {
        let key = egui::Id::new("open_matte_properties");
        if data.get_temp::<ct_model::ClipId>(key) == Some(clip.id) {
            data.remove::<ct_model::ClipId>(key);
            Some(true)
        } else {
            None
        }
    });
    egui::CollapsingHeader::new(tr("matte-title"))
        .id_salt(("matte", clip.id))
        .open(open)
        .show(ui, |ui| {
            let original = clip.effects.matte;
            let mut matte = original;
            let mut sources = vec![(None, tr("matte-none"))];
            let own_track = app.project().timeline.find(clip.id).map(|r| r.track);
            for (index, track) in app.project().timeline.tracks.iter().enumerate() {
                if Some(index) != own_track {
                    let name = track
                        .name
                        .clone()
                        .unwrap_or_else(|| format!("{} {}", tr("matte-track"), index + 1));
                    sources.push((Some(MatteSource::Track(track.id)), name));
                }
            }
            for item in &app.project().media {
                if !item.info.video.is_empty() {
                    sources.push((
                        Some(MatteSource::Media(item.id)),
                        format!("{}: {}", tr("matte-media"), item.name),
                    ));
                }
            }
            let mut source = matte.map(|m| m.source);
            let selected = sources
                .iter()
                .find(|(s, _)| *s == source)
                .map(|(_, n)| n.clone())
                .unwrap_or_else(|| tr("matte-missing"));
            let response = ComboBox::from_id_salt(("matte_source", clip.id.0))
                .selected_text(selected)
                .show_choices(ui, |ui| {
                    for (value, name) in sources {
                        ui.selectable_value(&mut source, value, name);
                    }
                });
            super::widgets::accessible_name(&response.response, &tr("matte-source"));
            if source != matte.map(|m| m.source) {
                matte = source.map(|source| Matte {
                    source,
                    mode: matte.map_or(MatteMode::Alpha, |m| m.mode),
                });
            }
            if let Some(matte) = &mut matte {
                let response = ComboBox::from_id_salt(("matte_mode", clip.id.0))
                    .selected_text(tr(matte.mode.label()))
                    .show_choices(ui, |ui| {
                        for mode in MatteMode::ALL {
                            ui.selectable_value(&mut matte.mode, mode, tr(mode.label()));
                        }
                    });
                super::widgets::accessible_name(&response.response, &tr("matte-mode"));
                ui.label(tr("matte-hint"));
            }
            if matte != original {
                app.finish_live_edit();
                app.edit("Matte", |p| {
                    let r = p.timeline.find(clip.id).ok_or(EditError::NotFound)?;
                    p.timeline.tracks[r.track].clips[r.index].effects.matte = matte;
                    Ok(())
                });
            }
        });
}
