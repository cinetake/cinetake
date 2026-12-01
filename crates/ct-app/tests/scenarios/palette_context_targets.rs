//! Contextual item commands retain their target and share visible-control edits.
use super::*;
use ct_app::ui::{annotations, captions, groups, motion_canvas};
use ct_model::{Annotation, Time, motion::MotionPath};

fn run(h: &mut Harness<'static, Option<EditorApp>>, label: String) {
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_idle();
    let palette = app(h).state.palette.as_mut().unwrap();
    palette.query = label;
    palette.selected = 0;
    h.run_idle();
    h.key_press(Key::Enter);
    h.run_idle();
    assert!(app(h).state.palette.is_none());
}

pub fn flow() {
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    let id = app(&mut h)
        .add_annotation(Annotation::text("Context target"), Some(0), Time::ZERO)
        .unwrap();
    app(&mut h).state.selection = vec![id];
    app(&mut h)
        .edit("Context fixture", |project| {
            let at = project.timeline.find(id).unwrap();
            project.timeline.tracks[at.track].clips[at.index]
                .transform
                .motion_path = Some(MotionPath::new(
                vec![[0.0, 0.0], [20.0, 30.0], [80.0, 10.0]],
                Time::from_seconds(2.0),
            ));
            Ok(())
        })
        .unwrap();
    h.run_idle();
    let before = app(&mut h).project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    let label = motion_canvas::commands::Command::RemovePath.label();
    h.get_by_label("Motion path").scroll_to_me();
    h.run_idle();
    h.get_by_label("Motion path").click();
    h.run_idle();
    h.get_by_label(&label).scroll_to_me();
    h.run_idle();
    h.get_by_label(&label).click();
    h.run_idle();
    let removed = app(&mut h).project().clone();
    assert!(
        removed
            .timeline
            .clip(id)
            .unwrap()
            .transform
            .motion_path
            .is_none()
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).project(), &before);
    run(&mut h, label);
    assert_eq!(app(&mut h).project(), &removed);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);

    let point = motion_canvas::commands::RemovePoint::for_selection(app(&mut h))[1];
    run(&mut h, point.label());
    assert_eq!(
        app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .transform
            .motion_path
            .as_ref()
            .unwrap()
            .points,
        vec![[0.0, 0.0], [80.0, 10.0]]
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();

    // Favorite management is a settings operation; inserting it is one project edit.
    run(&mut h, annotations::commands::Command::SaveFavorite.label());
    assert_eq!(app(&mut h).settings.favorite_annotations.len(), 1);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    let insert = annotations::commands::FavoriteCommand::for_index(app(&mut h), 0, false).unwrap();
    run(&mut h, insert.label());
    assert_ne!(app(&mut h).project(), &before);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).project(), &before);
    let remove = annotations::commands::FavoriteCommand::for_index(app(&mut h), 0, true).unwrap();
    run(&mut h, remove.label());
    assert!(app(&mut h).settings.favorite_annotations.is_empty());
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);

    captions::add(app(&mut h), Time::ZERO);
    app(&mut h).state.active_tool = ct_app::ui::tools::Tool::Captions;
    h.run_idle();
    let cue = app(&mut h).state.timeline.captions.selected.unwrap();
    let before_caption = app(&mut h).project().clone();
    let delete = captions::commands::Command::Delete.label();
    h.get_by_label(&delete).scroll_to_me();
    h.run_idle();
    h.get_by_label(&delete).click();
    h.run_idle();
    assert!(app(&mut h).project().timeline.captions.cues.is_empty());
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    app(&mut h).state.timeline.captions.selected = Some(cue);
    run(&mut h, delete);
    assert!(app(&mut h).project().timeline.captions.cues.is_empty());
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).project(), &before_caption);

    app(&mut h).state.selection = vec![id];
    groups::group_selection(app(&mut h));
    let group = app(&mut h).state.selection[0];
    groups::open(app(&mut h), group);
    h.run_idle();
    let root = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    // The earlier settings notification was created in English; screenshot the
    // current command view without a transient notice from the setup operation.
    app(&mut h).state.notice = None;
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        h.key_press_modifiers(Modifiers::COMMAND, Key::K);
        h.run_idle();
        app(&mut h).state.palette.as_mut().unwrap().query =
            groups::commands::Command::CloseCurrent.label();
        h.run_idle();
        screenshot(&mut h, &format!("block3c-palette-context-{suffix}"));
        h.key_press(Key::Escape);
        h.run_idle();
    }
    run(&mut h, groups::commands::Command::CloseCurrent.label());
    assert!(app(&mut h).doc.editor.path().is_empty());
    assert!(groups::commands::TabCommand::all(app(&mut h)).is_empty());
    assert_eq!(app(&mut h).root_project(), &root);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
}
