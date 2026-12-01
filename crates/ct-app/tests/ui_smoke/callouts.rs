use super::*;
use ct_app::ui::annotations::Category;
use ct_model::{ClipSource, Time};

pub fn run() {
    let video = generate_fixture(
        "phase9-keys.mkv",
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=0x223344:s=320x180:r=30:d=3",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
        ],
    );
    let cursor = video.with_extension(ct_brand::CURSOR_EXT);
    let file = std::fs::File::create(&cursor).unwrap();
    let mut writer = ct_model::cursor::CursorWriter::new(file, 320, 180).unwrap();
    for (ms, keys) in [(500, "Ctrl"), (580, "Ctrl+S"), (2000, "Alt+Tab")] {
        writer
            .write(&ct_model::cursor::CursorRecord::Key {
                t: Time::from_millis(ms),
                keys: keys.into(),
            })
            .unwrap();
    }
    writer.flush().unwrap();
    drop(writer);

    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h).import_recording(video, cursor);
    run_until(&mut h, |a| !a.project().timeline.all_clip_ids().is_empty());
    keep_recording_layout(&mut h);
    let a = app(&mut h);
    a.state.active_tool = ct_app::ui::tools::Tool::Annotations;
    a.state.annotations.category = Category::Keystrokes;
    let before = a.project().timeline.clone();
    h.run_idle();
    h.get_by_label("Generate keystroke callouts").click();
    h.run_idle();
    let ids = app(&mut h).state.selection.clone();
    assert_eq!(ids.len(), 2);
    let ClipSource::Annotation(first) =
        &app(&mut h).project().timeline.clip(ids[0]).unwrap().source
    else {
        panic!("text callout");
    };
    assert_eq!(first.text.as_ref().unwrap().text, "Ctrl + S");
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(&mut h).project().timeline,
        before,
        "one command restores the whole track"
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    app(&mut h).state.selection = vec![ids[0]];
    app(&mut h).state.playhead = Time::from_millis(800);
    h.run_idle();
    h.get_by_role(egui::accesskit::Role::MultilineTextInput)
        .focus();
    h.step();
    h.get_by_role(egui::accesskit::Role::MultilineTextInput)
        .type_text("!");
    h.step();
    app(&mut h).finish_live_edit();
    let ClipSource::Annotation(first) =
        &app(&mut h).project().timeline.clip(ids[0]).unwrap().source
    else {
        panic!("text callout");
    };
    assert!(first.text.as_ref().unwrap().text.ends_with('!'));
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        ct_i18n::set_language(language);
        h.run_idle();
        screenshot(&mut h, &format!("phase9-keystrokes-{suffix}"));
    }
    ct_i18n::set_language(Language::English);
    app(&mut h).state.annotations.category = Category::Sketches;
    h.run_idle();
    for label in ["Sketch circle", "Sketch arrow", "Sketch line"] {
        h.get_by_label(label).click();
        h.run_idle();
        let id = app(&mut h).state.selection[0];
        let ClipSource::Annotation(annotation) =
            &app(&mut h).project().timeline.clip(id).unwrap().source
        else {
            panic!("sketch");
        };
        assert!(annotation.sketch.is_some());
    }
    let id = app(&mut h).state.selection[0];
    h.get_by_label("Animate drawing").scroll_to_me();
    h.run_idle();
    h.get_by_label("Animate drawing").click();
    h.run_idle();
    let ClipSource::Annotation(annotation) =
        &app(&mut h).project().timeline.clip(id).unwrap().source
    else {
        panic!("sketch");
    };
    assert!(annotation.sketch.is_none());
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    h.get_by_role_and_label(egui::accesskit::Role::SpinButton, "Drawing duration")
        .scroll_to_me();
    h.run_idle();
    let from = h
        .get_by_role_and_label(egui::accesskit::Role::SpinButton, "Drawing duration")
        .rect()
        .center();
    h.hover_at(from);
    h.step();
    h.drag_at(from);
    h.step();
    h.hover_at(from + egui::vec2(30.0, 0.0));
    h.step();
    h.drop_at(from + egui::vec2(30.0, 0.0));
    h.run_idle();
    let ClipSource::Annotation(annotation) =
        &app(&mut h).project().timeline.clip(id).unwrap().source
    else {
        panic!("sketch");
    };
    assert_ne!(
        annotation.sketch.as_ref().unwrap().duration(),
        Time::from_seconds(1.0)
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    let ClipSource::Annotation(annotation) =
        &app(&mut h).project().timeline.clip(id).unwrap().source
    else {
        panic!("sketch");
    };
    assert_eq!(
        annotation.sketch.as_ref().unwrap().duration(),
        Time::from_seconds(1.0)
    );
    app(&mut h).state.playhead = Time::from_millis(1300);
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        ct_i18n::set_language(language);
        h.run_idle();
        screenshot(&mut h, &format!("phase9-sketches-{suffix}"));
    }
    ct_i18n::set_language(Language::English);
}
