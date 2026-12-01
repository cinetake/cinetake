//! The project header and transport remain usable beside both open drawers.
use super::*;
use ct_model::{Annotation, BackgroundKind, Clip, ClipSource, Time, Timeline};
use egui::accesskit::Role;
use egui_phosphor::regular as icon;

pub fn flow() {
    let mut h = harness(Language::German, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h)
        .edit("Workspace fixture", |project| {
            project.timeline = Timeline::with_tracks(3);
            let mut background = ct_app::ui::backgrounds::preset(BackgroundKind::Waves);
            background.colors = [[12, 24, 40, 255], [26, 82, 94, 255], [116, 188, 170, 255]];
            project.timeline.insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(12.0),
                    ClipSource::Background(background),
                    Time::ZERO,
                    None,
                ),
            )?;
            for (track, content, size, y) in [
                (1, "Deine Aufnahme.\nDein Feinschliff.", 88.0, -80.0),
                (2, "Aufnehmen  /  Schneiden  /  Teilen", 32.0, 180.0),
            ] {
                let mut text = Annotation::text(content);
                text.size = [1500.0, 300.0];
                text.text.as_mut().unwrap().size = size;
                text.text.as_mut().unwrap().bold = track == 1;
                let mut clip = Clip::new(
                    Time::ZERO,
                    Time::from_seconds(12.0),
                    ClipSource::Annotation(Box::new(text)),
                    Time::ZERO,
                    None,
                );
                clip.transform.position.value = [0.0, y];
                project.timeline.insert_clip(track, clip)?;
            }
            Ok(())
        })
        .unwrap();
    let before = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    app(&mut h).state.timeline.pixels_per_second = 85.0;
    for (theme, suffix) in [(ThemeChoice::Dark, "dark"), (ThemeChoice::Light, "light")] {
        let ctx = h.ctx.clone();
        app(&mut h).set_theme(&ctx, theme);
        app(&mut h).set_language(&ctx, Some(Language::German));
        h.set_size(egui::vec2(1440.0, 900.0));
        h.run_idle();
        screenshot(&mut h, &format!("workspace-{suffix}-de"));
        // A long name must truncate without displacing the actions at minimum size.
        app(&mut h).doc.path = Some(std::path::PathBuf::from(format!(
            "{}.ctproj",
            "Very long project name ".repeat(12)
        )));
        for language in [Language::English, Language::German, Language::Russian] {
            app(&mut h).set_language(&ctx, Some(language));
            h.set_size(egui::vec2(960.0, 600.0));
            h.run_idle();
            let screen = h.ctx.viewport_rect();
            assert!(
                app(&mut h).state.canvas.last_view.height() >= 80.0,
                "minimum window retains a usable preview"
            );
            let transport =
                egui::containers::panel::PanelState::load(&h.ctx, egui::Id::new("transport"))
                    .unwrap()
                    .outer_rect;
            for action in [
                Action::GotoStart,
                Action::PrevFrame,
                Action::PlayPause,
                Action::NextFrame,
                Action::GotoEnd,
            ] {
                let rect = h.get_by_label_contains(&action.label()).rect();
                assert!(
                    transport.contains_rect(rect),
                    "{} outside transport: {rect:?} / {transport:?}",
                    action.label()
                );
                assert!(screen.contains_rect(rect));
            }
            for (glyph, key) in [
                (icon::RECORD, "toolbar-record"),
                (icon::EXPORT, "toolbar-export"),
            ] {
                let label = format!("{glyph}  {}", ct_i18n::tr(key));
                assert!(screen.contains_rect(h.get_by_role_and_label(Role::Button, &label).rect()));
            }
            let position = app(&mut h).state.playhead;
            h.get_by_label_contains(&Action::NextFrame.label()).click();
            h.run_idle();
            assert!(
                app(&mut h).state.playhead > position,
                "the visible transport receives its click"
            );
            screenshot(
                &mut h,
                &format!("workspace-{suffix}-narrow-{}", language.code()),
            );
        }
        app(&mut h).doc.path = None;
    }
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
}
