use super::*;
use ct_app::ui::{
    canvas::{CanvasMode, CanvasZoom},
    fullscreen_preview,
};
use ct_model::{Clip, ClipSource, Time};
use egui::accesskit::Role;

pub fn flow() {
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    let clip = app(&mut h)
        .edit("Fullscreen fixture", |p| {
            p.settings.canvas = [640, 360];
            p.timeline.insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(10.0),
                    ClipSource::Color([25, 90, 220, 255]),
                    Time::ZERO,
                    None,
                ),
            )
        })
        .unwrap();
    let group = app(&mut h)
        .edit("Review group", |p| {
            let group = p.timeline.group_clips(&[clip])?;
            let at = p.timeline.find(group).unwrap();
            p.timeline.tracks[at.track].clips[at.index].name = Some("Review group".into());
            Ok(group)
        })
        .unwrap();
    ct_app::ui::groups::open(app(&mut h), group);
    app(&mut h).state.selection = vec![clip];
    app(&mut h).state.canvas.pan = [35.0, -20.0];
    app(&mut h).state.canvas.zoom = CanvasZoom::Percent(150);
    app(&mut h).state.canvas.mode = CanvasMode::Crop;
    h.run_idle();
    let before = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    h.input_mut()
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .fullscreen = Some(false);
    h.key_press(Key::F11);
    h.run_idle();
    assert!(app(&mut h).state.fullscreen_preview.is_open());
    let rect = app(&mut h).state.fullscreen_preview.last_rect.unwrap();
    assert!(
        rect.width() > 1200.0,
        "composition fills the available window"
    );
    assert!(
        h.query_by_label("Crop left").is_none(),
        "review has no edit handles"
    );
    if let Ok(image) = h.render() {
        let pixel = image.get_pixel(rect.center().x as u32, rect.center().y as u32);
        assert!(
            pixel[2] > 200 && pixel[0] < 40,
            "actual composition is visible: {pixel:?}"
        );
    }
    h.key_press(Key::Delete);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    for action in [
        Action::Duplicate,
        Action::Split,
        Action::ImportMedia,
        Action::NewProject,
    ] {
        app(&mut h).state.run(action);
    }
    h.input_mut()
        .dropped_files
        .push(std::sync::Arc::new(Dropped(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fullscreen-must-not-import.png"),
        )));
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    assert!(app(&mut h).media.entries().is_empty());
    assert!(app(&mut h).state.fullscreen_preview.is_open());

    app(&mut h).state.run(Action::NextFrame);
    h.run_idle();
    let frame = app(&mut h).frame_rate().frame_duration();
    assert_eq!(app(&mut h).state.playhead, frame);
    h.get_by_role_and_label(Role::Slider, "Review position")
        .click();
    h.run_idle();
    assert!(app(&mut h).state.playhead > Time::from_seconds(3.0));
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_steps(3);
        h.run_idle();
        screenshot(&mut h, &format!("phase10d-fullscreen-{suffix}"));
    }
    h.key_press(Key::Escape);
    app(&mut h).state.run(Action::Delete);
    h.run_idle();
    assert!(!app(&mut h).state.fullscreen_preview.is_open());
    assert_eq!(app(&mut h).state.selection, [clip]);
    assert_eq!(app(&mut h).doc.editor.path(), &[group]);
    assert_eq!(app(&mut h).state.canvas.pan, [35.0, -20.0]);
    assert_eq!(app(&mut h).state.canvas.zoom, CanvasZoom::Percent(150));
    assert_eq!(app(&mut h).state.canvas.mode, CanvasMode::Crop);
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);

    let ctx = h.ctx.clone();
    app(&mut h).set_language(&ctx, Some(Language::English));
    h.run_idle();
    h.key_press(Key::F11);
    h.run_idle();
    assert!(app(&mut h).state.fullscreen_preview.is_open());
    h.key_press(Key::F11);
    h.run_idle();
    assert!(!app(&mut h).state.fullscreen_preview.is_open());

    app(&mut h).state.run(Action::FullscreenPreview);
    app(&mut h).state.run(Action::Delete);
    h.run_idle();
    assert!(app(&mut h).state.fullscreen_preview.is_open());
    assert_eq!(app(&mut h).root_project(), &before);
    app(&mut h).state.run(Action::FullscreenPreview);
    app(&mut h).state.run(Action::Duplicate);
    h.run_idle();
    assert!(!app(&mut h).state.fullscreen_preview.is_open());
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);

    use ct_app::shortcuts::{Binding, Target};
    app(&mut h)
        .settings
        .shortcuts
        .set(
            Target::Action(Action::FullscreenPreview),
            Some(Binding::from_shortcut(egui::KeyboardShortcut::new(
                Modifiers::COMMAND,
                Key::F7,
            ))),
        )
        .unwrap();
    app(&mut h)
        .settings
        .shortcuts
        .set(
            Target::Action(Action::NextFrame),
            Some(Binding::from_shortcut(egui::KeyboardShortcut::new(
                Modifiers::NONE,
                Key::F11,
            ))),
        )
        .unwrap();
    h.key_press(Key::F11);
    h.run_idle();
    assert!(!app(&mut h).state.fullscreen_preview.is_open());
    h.key_press_modifiers(Modifiers::COMMAND, Key::F7);
    h.run_idle();
    assert!(app(&mut h).state.fullscreen_preview.is_open());
    let previous = app(&mut h).state.playhead;
    h.key_press(Key::F11);
    h.run_idle();
    assert!(
        app(&mut h).state.fullscreen_preview.is_open(),
        "rebound F11 is transport, not exit"
    );
    assert!(app(&mut h).state.playhead > previous);
    h.key_press_modifiers(Modifiers::COMMAND, Key::F7);
    h.run_idle();
    assert!(!app(&mut h).state.fullscreen_preview.is_open());
    app(&mut h).settings.shortcuts = Default::default();

    h.key_press(Key::F11);
    h.run_idle();
    h.input_mut()
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .events
        .push(egui::ViewportEvent::Close);
    h.run_steps(3);
    assert!(!app(&mut h).state.fullscreen_preview.is_open());
    assert!(matches!(
        app(&mut h).state.pending,
        Some(ct_app::app::Pending::Quit)
    ));
    h.get_by_label("Cancel").click();
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    fullscreen_preview::exit(&ctx, app(&mut h));

    let source = generate_fixture(
        "fullscreen-preview-source.mkv",
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=red:s=64x36:r=10:d=2",
            "-c:v",
            "ffv1",
        ],
    );
    app(&mut h).import_files(vec![source]);
    h.run_idle();
    let media = app(&mut h).root_project().media[0].id;
    app(&mut h).open_preview(&ctx, media);
    h.run_idle();
    app(&mut h)
        .preview
        .as_mut()
        .unwrap()
        .player_mut()
        .seek(Time::from_seconds(0.5));
    app(&mut h).preview.as_mut().unwrap().player_mut().play();
    fullscreen_preview::toggle(&ctx, app(&mut h));
    assert!(
        app(&mut h).preview.is_none(),
        "composition review takes precedence over the bin player"
    );
    h.run_idle();
    h.key_press(Key::Escape);
    h.run_idle();
    let restored = app(&mut h).preview.as_ref().unwrap();
    assert_eq!(restored.media, media);
    assert!(
        !restored.player().is_playing(),
        "restored source remains paused"
    );
    assert!(!app(&mut h).player.is_playing());
}

#[derive(Debug)]
struct Dropped(std::path::PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &std::path::Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|error| error.to_string())
    }
}
