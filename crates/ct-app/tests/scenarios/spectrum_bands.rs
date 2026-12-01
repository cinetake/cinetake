//! The real inspector must expose a discrete, undoable spectrum band selection.
use super::*;
use ct_app::composition_levels::Status;
use ct_model::{Annotation, ClipSource, Time};
use egui::accesskit::Role;

pub fn flow() {
    let source = generate_fixture(
        "spectrum-bands-ui.wav",
        &[
            "-f",
            "lavfi",
            "-i",
            "aevalsrc=0.25*sin(2*PI*843.75*t)|0.0625*sin(2*PI*1968.75*t):s=48000:d=2",
            "-c:a",
            "pcm_f32le",
        ],
    );
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    app(&mut h).edit("Generated spectrum canvas", |project| {
        project.settings.canvas = [640, 360];
        Ok(())
    });
    app(&mut h).import_files(vec![source]);
    run_until(&mut h, |app| !app.project().media.is_empty());
    let media = app(&mut h).project().media[0].id;
    app(&mut h).add_media_to_timeline(media, 0, Time::ZERO);
    let mut annotation = Annotation::audio_spectrum();
    annotation.style.fill = Some([235, 60, 160, 255]);
    let id = app(&mut h)
        .add_annotation(annotation, Some(1), Time::ZERO)
        .unwrap();
    app(&mut h).state.selection = vec![id];
    app(&mut h).state.playhead = Time::from_millis(200);
    h.run_idle();
    ready(&mut h);
    let audio_stamp = app(&mut h).composition_levels.stamp();
    let ctx = h.ctx.clone();
    let audio = app(&mut h).audio_level_status(&ctx, Time::from_millis(200));
    h.get_by_role_and_label(Role::ComboBox, "Spectrum bands")
        .scroll_to_me();
    h.run_idle();
    assert_preview(&mut h, 330.0);
    assert_eq!(app(&mut h).composition_levels.stamp(), audio_stamp);
    assert_eq!(
        app(&mut h).audio_level_status(&ctx, Time::from_millis(200)),
        audio
    );
    let before = app(&mut h).root_project().clone();
    h.get_by_role_and_label(Role::ComboBox, "Spectrum bands")
        .click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "8").click();
    h.run_idle();
    assert_preview(&mut h, 360.0);
    assert_eq!(app(&mut h).composition_levels.stamp(), audio_stamp);
    assert_eq!(
        app(&mut h).audio_level_status(&ctx, Time::from_millis(200)),
        audio
    );
    let ClipSource::Annotation(annotation) =
        &app(&mut h).project().timeline.clip(id).unwrap().source
    else {
        panic!("spectrum");
    };
    assert_eq!(
        serde_json::to_value(annotation).unwrap()["spectrum_bands"],
        8
    );
    let changed = app(&mut h).root_project().clone();
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before);
    assert_preview(&mut h, 330.0);
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &changed);
    assert_preview(&mut h, 360.0);
    // Undo/Redo renews the editor's scope epoch independently of visual styles.
    // Compare subsequent direct choices against that new, warmed identity.
    ready(&mut h);
    let audio_stamp = app(&mut h).composition_levels.stamp();
    for (language, suffix, count) in [
        (Language::English, "en", "8"),
        (Language::German, "de", "16"),
        (Language::Russian, "ru", "32"),
    ] {
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        let label = ct_i18n::tr("audio-spectrum-bands");
        h.get_by_role_and_label(Role::ComboBox, &label)
            .scroll_to_me();
        h.run_idle();
        h.get_by_role_and_label(Role::ComboBox, &label).click();
        h.run_steps(3);
        h.get_by_role_and_label(Role::Button, count).click();
        h.run_idle();
        let history = app(&mut h).doc.editor.undo_id();
        h.get_by_role_and_label(Role::ComboBox, &label).click();
        h.run_steps(3);
        screenshot(&mut h, &format!("spectrum-bands-{suffix}"));
        h.get_by_role_and_label(Role::Button, count).click();
        h.run_idle();
        assert_eq!(
            app(&mut h).doc.editor.undo_id(),
            history,
            "reselecting creates no Undo"
        );
        assert_eq!(app(&mut h).composition_levels.stamp(), audio_stamp);
        assert_preview(
            &mut h,
            match count {
                "8" => 360.0,
                "16" => 340.0,
                _ => 330.0,
            },
        );
    }
}

fn ready(h: &mut Harness<'static, Option<EditorApp>>) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        h.run_steps(1);
        let ctx = h.ctx.clone();
        match app(h).audio_level_status(&ctx, Time::from_millis(200)) {
            Status::ReadySpectrum {
                spectrum: Some(_), ..
            } => {
                h.run_idle();
                return;
            }
            Status::Pending if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(5))
            }
            other => panic!("generated spectrum did not become ready: {other:?}"),
        }
    }
}

fn assert_preview(h: &mut Harness<'static, Option<EditorApp>>, x: f32) {
    let rect = app(h).state.canvas.last_view;
    let image = h.render().unwrap();
    let pixel = image.get_pixel(
        (rect.left() + rect.width() * x / 640.0) as u32,
        (rect.top() + rect.height() * 100.0 / 360.0) as u32,
    );
    assert!(
        pixel[0] > 180 && pixel[1] < 100 && pixel[2] > 100,
        "the selected band width must reach the real stage: {pixel:?}"
    );
}
