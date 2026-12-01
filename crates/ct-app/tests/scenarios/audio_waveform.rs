//! Actual drawer/palette insertion, one-gesture Undo and signed preview pixels.
use super::*;
use ct_app::composition_levels::Status;
use ct_app::ui::{annotations, camera, quick_layout};
use ct_model::{ClipId, ClipSource, Time};

#[path = "audio_waveform/preview.rs"]
mod preview;
use preview::{assert_polarity, ready};

fn annotation(h: &mut Harness<'static, Option<EditorApp>>, id: ClipId) -> ct_model::Annotation {
    let ClipSource::Annotation(value) = &app(h).project().timeline.clip(id).unwrap().source else {
        panic!("selected waveform remains editable");
    };
    value.as_ref().clone()
}

fn choose_display_window(h: &mut Harness<'static, Option<EditorApp>>, id: ClipId) {
    use ct_model::annotation::WaveformDisplayWindow;
    use egui::accesskit::Role;

    let before = app(h).root_project().clone();
    let label = ct_i18n::tr("audio-waveform-window");
    let choice = ct_i18n::tr!("audio-waveform-window-value", duration = 250);
    h.get_by_role_and_label(Role::ComboBox, &label)
        .scroll_to_me();
    h.run_idle();
    h.get_by_role_and_label(Role::ComboBox, &label).click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, &choice).click();
    h.run_idle();
    let mut after = before.clone();
    after.timeline.for_each_clip_mut(|clip| {
        if clip.id == id
            && let ClipSource::Annotation(annotation) = &mut clip.source
        {
            annotation.waveform_window_ms = WaveformDisplayWindow::QuarterSecond;
        }
    });
    assert_eq!(app(h).root_project(), &after);
    let current =
        annotations::commands::Command::SetWaveformWindow(WaveformDisplayWindow::QuarterSecond);
    assert!(!current.enabled(app(h)));
    app(h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(h).root_project(),
        &before,
        "one display choice, one Undo"
    );
    app(h).state.selection = vec![id];
    h.run_idle();
}

pub fn flow() {
    let source = generate_fixture(
        "phase13-waveform-stereo.wav",
        &[
            "-f",
            "lavfi",
            "-i",
            "aevalsrc=if(lt(t\\,0.9)\\,0.75\\,-0.75)|if(lt(t\\,0.9)\\,-0.5\\,0.5):s=48000:d=2",
            "-c:a",
            "pcm_f32le",
        ],
    );
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    app(&mut h).edit("Generated waveform fixture", |p| {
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
    let before = app(&mut h).project().clone();
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Stereo waveform")
        .click();
    h.run_idle();
    let id = app(&mut h).state.selection[0];
    assert!(matches!(
        annotation(&mut h, id).kind,
        ct_model::annotation::AnnotationKind::AudioWaveform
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
    choose_display_window(&mut h, id);
    let original = annotation(&mut h, id);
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
    assert_polarity(&mut h, rect, true);
    ready(&mut h, late, false);
    let rect = app(&mut h).state.canvas.last_view;
    assert_polarity(&mut h, rect, false);
    ready(&mut h, early, true);
    app(&mut h).state.selection = vec![id];
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        screenshot(&mut h, &format!("phase13-stereo-waveform-{suffix}"));
    }
    let ctx = h.ctx.clone();
    app(&mut h).set_language(&ctx, Some(Language::English));
    app(&mut h).state.selection.clear();
    h.key_press(Key::F11);
    h.run_idle();
    let rect = app(&mut h).state.fullscreen_preview.last_rect.unwrap();
    assert_polarity(&mut h, rect, true);
    h.key_press(Key::Escape);
    h.run_idle();
    camera::Command::Enable.execute(app(&mut h));
    camera::open(app(&mut h));
    h.run_idle();
    let rect = h.get_by_label(&ct_i18n::tr("camera-overview")).rect();
    assert_polarity(&mut h, rect, true);
    quick_layout::open(app(&mut h), id, None);
    h.run_steps(3);
    ready(&mut h, late, false);
    let rect = h.get_by_label(&ct_i18n::tr("quick-layout-preview")).rect();
    assert_polarity(&mut h, rect, true); // Captured early time, not the main playhead.
    app(&mut h).refresh_audio_levels();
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
    assert_polarity(&mut h, rect, false);
    h.get_by_label(&ct_i18n::tr("quick-layout-skip")).click();
    h.run_idle();
    let count = app(&mut h).project().timeline.clips_recursive().len();
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_idle();
    app(&mut h).state.palette.as_mut().unwrap().query = "Stereo waveform".into();
    h.run_idle();
    h.key_press(Key::Enter);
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
}
