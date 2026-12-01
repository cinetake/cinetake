//! Actual spectrum tile/palette insertion, one-gesture Undo and frequency pixels.
use super::*;
use ct_app::composition_levels::Status;
use ct_app::ui::{annotations, camera, quick_layout};
use ct_model::{ClipId, ClipSource, Time};

#[path = "audio_spectrum/preview.rs"]
mod preview;
use preview::{assert_spectrum, ready};

fn annotation(h: &mut Harness<'static, Option<EditorApp>>, id: ClipId) -> ct_model::Annotation {
    let ClipSource::Annotation(value) = &app(h).project().timeline.clip(id).unwrap().source else {
        panic!("selected spectrum remains editable");
    };
    value.as_ref().clone()
}

pub fn flow() {
    let source = generate_fixture(
        "phase13-spectrum-stereo.wav",
        &[
            "-f",
            "lavfi",
            "-i",
            "aevalsrc=0.25*sin(2*PI*if(lt(t\\,1)\\,843.75\\,4945.3125)*t)|0.0625*sin(2*PI*if(lt(t\\,1)\\,1968.75\\,21093.75)*t):s=48000:d=2",
            "-c:a",
            "pcm_f32le",
        ],
    );
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    app(&mut h).edit("Generated spectrum fixture", |p| {
        p.settings.canvas = [640, 360];
        Ok(())
    });
    app(&mut h).import_files(vec![source]);
    run_until(&mut h, |a| !a.project().media.is_empty());
    let media = app(&mut h).project().media[0].id;
    app(&mut h).add_media_to_timeline(media, 0, Time::ZERO);
    app(&mut h).state.active_tool = ct_app::ui::tools::Tool::Annotations;
    h.run_idle();
    h.get_by_label_contains("Audio visualizers").click();
    h.run_idle();
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Stereo spectrum")
        .scroll_to_me();
    h.run_idle();
    let tile = h
        .get_by_role_and_label(egui::accesskit::Role::Button, "Stereo spectrum")
        .rect();
    preview::assert_thumbnail(&mut h, tile);
    let before = app(&mut h).project().clone();
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Stereo spectrum")
        .click();
    h.run_idle();
    let id = app(&mut h).state.selection[0];
    assert!(matches!(
        annotation(&mut h, id).kind,
        ct_model::annotation::AnnotationKind::AudioSpectrum
    ));
    let inserted = app(&mut h).project().clone();
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).project(), &before, "one insertion, one Undo");
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).project(), &inserted);
    app(&mut h).state.selection = vec![id];
    h.run_idle();
    let original = annotation(&mut h, id);
    assert_eq!(app(&mut h).project().required_version(), 14);
    assert_eq!(
        ct_model::Project::from_json(&app(&mut h).project().to_json(None).unwrap(), None).unwrap(),
        *app(&mut h).project()
    );
    // Headless app settings have no user path; this exercises the actual favorite.
    annotations::commands::Command::SaveFavorite.execute(app(&mut h));
    annotations::commands::Command::Open(annotations::Category::Favorites).execute(app(&mut h));
    h.run_idle();
    let favorite = h
        .get_by_role_and_label(egui::accesskit::Role::Button, "Stereo spectrum")
        .rect();
    preview::assert_thumbnail(&mut h, favorite);
    let count = app(&mut h).project().timeline.clips_recursive().len();
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Stereo spectrum")
        .click();
    h.run_idle();
    assert_eq!(
        app(&mut h).project().timeline.clips_recursive().len(),
        count + 1
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(&mut h).project().timeline.clips_recursive().len(),
        count
    );
    app(&mut h).state.selection = vec![id];
    annotations::commands::Command::Open(annotations::Category::Visualizers).execute(app(&mut h));
    h.run_idle();
    h.get_by_role_and_label(egui::accesskit::Role::SpinButton, "Width")
        .scroll_to_me();
    h.run_idle();
    let from = h
        .get_by_role_and_label(egui::accesskit::Role::SpinButton, "Width")
        .rect()
        .center();
    drag_between(&mut h, from, from + egui::vec2(32.0, 0.0));
    h.run_idle();
    let resized = annotation(&mut h, id);
    assert_ne!(resized.size, original.size);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        annotation(&mut h, id),
        original,
        "one properties gesture, one Undo"
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(annotation(&mut h, id), resized);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert!(!annotations::commands::Command::AddText.enabled(app(&mut h)));
    assert!(!annotations::commands::Command::ToggleSketch.enabled(app(&mut h)));
    let early = Time::from_seconds(0.2);
    let late = Time::from_seconds(1.2);
    ready(&mut h, early, true);
    app(&mut h).state.selection.clear();
    h.run_idle();
    let rect = app(&mut h).state.canvas.last_view;
    assert_spectrum(&mut h, rect, true);
    ready(&mut h, late, false);
    let rect = app(&mut h).state.canvas.last_view;
    assert_spectrum(&mut h, rect, false);
    app(&mut h).state.playhead = Time::ZERO;
    h.run_idle();
    let ctx = h.ctx.clone();
    assert!(matches!(
        app(&mut h).audio_level_status(&ctx, Time::ZERO),
        Status::ReadySpectrum { spectrum: None, .. }
    ));
    let rect = app(&mut h).state.canvas.last_view;
    preview::assert_blank(&mut h, rect);
    ready(&mut h, early, true);
    app(&mut h).state.selection = vec![id];
    // The setup notice was created in English before switching the UI language.
    app(&mut h).state.notice = None;
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        screenshot(&mut h, &format!("phase13-stereo-spectrum-{suffix}"));
    }
    let ctx = h.ctx.clone();
    app(&mut h).set_language(&ctx, Some(Language::English));
    app(&mut h).state.selection.clear();
    h.key_press(Key::F11);
    h.run_idle();
    let rect = app(&mut h).state.fullscreen_preview.last_rect.unwrap();
    assert_spectrum(&mut h, rect, true);
    h.key_press(Key::Escape);
    h.run_idle();
    camera::Command::Enable.execute(app(&mut h));
    camera::open(app(&mut h));
    h.run_idle();
    let rect = h.get_by_label(&ct_i18n::tr("camera-overview")).rect();
    assert_spectrum(&mut h, rect, true);
    quick_layout::open(app(&mut h), id, None);
    h.run_steps(3);
    ready(&mut h, late, false);
    let rect = h.get_by_label(&ct_i18n::tr("quick-layout-preview")).rect();
    assert_spectrum(&mut h, rect, true); // Captured early time, not the main playhead.
    app(&mut h).refresh_audio_levels();
    // Refresh starts asynchronous analysis; wait for its existing ready condition.
    ready(&mut h, late, false);
    h.run_idle();
    assert!(
        h.query_by_label(&ct_i18n::tr("audio-levels-stale"))
            .is_some()
    );
    h.get_by_label(&ct_i18n::tr("audio-levels-layout-refresh"))
        .click();
    h.run_idle();
    ready(&mut h, late, false);
    let rect = h.get_by_label(&ct_i18n::tr("quick-layout-preview")).rect();
    assert_spectrum(&mut h, rect, false);
    h.get_by_label(&ct_i18n::tr("quick-layout-skip")).click();
    h.run_idle();
    let count = app(&mut h).project().timeline.clips_recursive().len();
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_idle();
    app(&mut h).state.palette.as_mut().unwrap().query = "Stereo spectrum".into();
    h.run_idle();
    // Saved favorite actions also match this query. Choose the actual preset
    // row instead of assuming the first search result inserts an annotation.
    let preset =
        ct_app::palette_commands::Command::Annotation(annotations::Category::Visualizers, 2);
    super::palette_canvas_media::palette_row(&h, &preset.label()).click();
    ready(&mut h, late, false);
    assert_eq!(
        app(&mut h).project().timeline.clips_recursive().len(),
        count + 1
    );
    app(&mut h).state.run(Action::Undo);
    ready(&mut h, late, false);
    assert_eq!(
        app(&mut h).project().timeline.clips_recursive().len(),
        count
    );
}
