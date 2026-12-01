use ct_app::{
    EditorApp,
    palette_commands::{self, Command},
    settings::Settings,
};
use ct_model::{
    Clip, ClipSource, Time,
    transition::{Direction, TransitionKind},
};

#[test]
fn crop_and_extended_transitions_are_discoverable_and_respect_ancestor_locks() {
    let context = egui::Context::default();
    let mut app = EditorApp::new(&context, Settings::default(), None, None);
    let (child, group) = app
        .edit("Fixture", |project| {
            let child = project.timeline.insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(3.0),
                    ClipSource::Color([255; 4]),
                    Time::ZERO,
                    None,
                ),
            )?;
            let group = project.timeline.group_clips(&[child])?;
            Ok((child, group))
        })
        .unwrap();
    app.doc.editor.focus(vec![group]);
    app.state.selection = vec![child];
    let commands = [
        Command::Crop(ct_app::ui::properties::crop::Command::Toggle),
        Command::Transition(TransitionKind::Iris),
        Command::Transition(TransitionKind::Blur),
        Command::Transition(TransitionKind::Cube(Direction::Left)),
        Command::Transition(TransitionKind::PageFlip(Direction::Left)),
    ];
    for command in commands {
        assert!(palette_commands::all().contains(&command));
        assert!(palette_commands::matches(&command.label()).contains(&command));
        assert!(command.enabled(&app));
    }
    app.edit_root("Lock parent", |project| {
        let at = project.timeline.find(group).unwrap();
        project.timeline.tracks[at.track].locked = true;
        Ok(())
    });
    let before = app.root_project().clone();
    let undo = app.doc.editor.undo_id();
    for command in commands {
        assert!(
            !command.enabled(&app),
            "{command:?} must show its ancestor lock"
        );
        command.execute(&mut app, &context);
    }
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
}
