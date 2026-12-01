//! Generates text clips in one undoable command; no log data is copied to settings.

use ct_i18n::tr;
use ct_model::callouts::keystroke_clips;
use ct_model::cursor::CursorTrack;
use ct_model::{Clip, Time};
use egui::{DragValue, RichText, Ui};

use crate::app::EditorApp;
use crate::theme::Palette;

pub fn show(ui: &mut Ui, app: &mut EditorApp, palette: &Palette) {
    ui.label(
        RichText::new(tr("keystroke-hint"))
            .small()
            .color(palette.text_weak),
    );
    ui.add_space(8.0);
    let options = &mut app.state.annotations.callout_options;
    let mut window = options.combine_window.as_seconds() * 1000.0;
    let mut duration = options.display_duration.as_seconds();
    ui.horizontal(|ui| {
        ui.label(tr("keystroke-window"));
        let response = ui.add(
            DragValue::new(&mut window)
                .range(0.0..=1000.0)
                .suffix(" ms"),
        );
        crate::ui::widgets::accessible_name(&response, &tr("keystroke-window"));
        if response.changed() {
            options.combine_window = Time::from_seconds(window / 1000.0);
        }
    });
    ui.horizontal(|ui| {
        ui.label(tr("keystroke-duration"));
        let response = ui.add(
            DragValue::new(&mut duration)
                .range(0.1..=10.0)
                .speed(0.05)
                .suffix(" s"),
        );
        crate::ui::widgets::accessible_name(&response, &tr("keystroke-duration"));
        if response.changed() {
            options.display_duration = Time::from_seconds(duration);
        }
    });
    let has_recording = app.state.selection.iter().any(|id| {
        app.project()
            .timeline
            .clip(*id)
            .is_some_and(|clip| !clip.is_still() && app.project().cursor_path(clip).is_some())
    });
    if ui
        .add_enabled(has_recording, egui::Button::new(tr("keystroke-generate")))
        .clicked()
    {
        generate(app);
    }
    if !has_recording {
        ui.label(
            RichText::new(tr("keystroke-select-recording"))
                .small()
                .color(palette.text_weak),
        );
    }
}

pub fn generate(app: &mut EditorApp) {
    let options = app.state.annotations.callout_options;
    let canvas = app.project().settings.canvas;
    let mut groups: Vec<Vec<Clip>> = Vec::new();
    for id in &app.state.selection {
        if app
            .project()
            .timeline
            .find(*id)
            .is_some_and(|at| app.project().timeline.tracks[at.track].locked)
        {
            continue;
        }
        let Some(clip) = app.project().timeline.clip(*id) else {
            continue;
        };
        if !clip.source.has_video() || clip.is_still() {
            continue;
        }
        let Some(path) = app.project().cursor_path(clip) else {
            continue;
        };
        let Ok(log) = CursorTrack::load(path) else {
            app.notify(tr("keystroke-read-error"), true);
            return;
        };
        let clips = keystroke_clips(clip, &log.keys, options, canvas);
        if !clips.is_empty() {
            groups.push(clips);
        }
    }
    if groups.is_empty() {
        app.notify(tr("keystroke-empty"), false);
        return;
    }
    let track_name = tr("keystroke-track");
    let Some(ids) = app.edit(&tr("keystroke-generate"), |project| {
        let mut ids = Vec::new();
        for clips in groups {
            let index = project.timeline.tracks.len();
            project.timeline.add_track(index);
            project.timeline.tracks[index].name = Some(track_name.clone());
            for mut clip in clips {
                if let ct_model::ClipSource::Annotation(annotation) = &mut clip.source {
                    project.theme_annotation(annotation);
                }
                ids.push(project.timeline.insert_clip(index, clip)?);
            }
        }
        Ok(ids)
    }) else {
        return;
    };
    app.set_selection(ids);
    app.settings.show_properties = true;
}
