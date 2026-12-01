//! Independent operation inventory and locked-scope checks for palette completion.
use ct_app::ui::{
    annotations::Category,
    tools::Tool,
    visual_fx::{FxKind, FxPayload},
};
use ct_app::{
    EditorApp,
    palette_commands::{self, Command, ContextCommand},
    settings::Settings,
};
use ct_model::{Clip, ClipSource, Group, Time, Timeline};

fn app() -> (egui::Context, EditorApp) {
    let ctx = egui::Context::default();
    let app = EditorApp::new(
        &ctx,
        Settings {
            language: Some(ct_i18n::Language::English),
            ..Settings::default()
        },
        None,
        None,
    );
    (ctx, app)
}

#[test]
fn existing_context_controls_are_discoverable_by_their_visible_name() {
    let (_ctx, _app) = app();
    // Handwritten from actual controls; deliberately independent of Command::ALL.
    let labels: Vec<_> = palette_commands::all()
        .into_iter()
        .map(Command::label)
        .collect();
    let missing: Vec<_> = [
        "Delete caption",
        "Remove motion path",
        "Add corner keyframes",
        "Remove corner keyframes",
        "Remove corner pin",
        "Remove Marker",
        "Add to favorites",
        "Add text",
        "Animate drawing",
    ]
    .into_iter()
    .filter(|name| !labels.iter().any(|label| label.ends_with(name)))
    .collect();
    assert!(
        missing.is_empty(),
        "visible operations absent from the palette: {missing:?}"
    );
}

#[test]
fn locked_ancestor_disables_mutating_palette_entries_but_keeps_tool_navigation() {
    let (ctx, mut app) = app();
    let mut child = Timeline::default();
    child.add_track(0);
    let child_id = child
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(3.0),
                ClipSource::Color([80, 120, 180, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let mut wrapper = None;
    app.doc.editor.apply_untracked(|project| {
        wrapper = Some(
            project
                .timeline
                .insert_clip(
                    0,
                    Clip::new(
                        Time::ZERO,
                        Time::from_seconds(3.0),
                        ClipSource::Group(Box::new(Group::new(child))),
                        Time::ZERO,
                        None,
                    ),
                )
                .unwrap(),
        );
        project.timeline.tracks[0].locked = true;
    });
    ct_app::ui::groups::open(&mut app, wrapper.unwrap());
    app.state.selection = vec![child_id];
    assert!(app.is_focused_scope_locked());
    assert!(Command::Tool(Tool::Animations).enabled(&app));
    let mutations = [
        Command::Visual(FxPayload::Effect(FxKind::Shadow)),
        Command::Annotation(Category::Callouts, 0),
        Command::Context(ContextCommand::AddCaption),
        Command::Context(ContextCommand::ImportCaptions),
        Command::Context(ContextCommand::DrawPath),
        Command::Context(ContextCommand::EditCorners),
    ];
    let enabled: Vec<_> = mutations
        .iter()
        .filter(|c| c.enabled(&app))
        .map(|c| c.label())
        .collect();
    assert!(
        enabled.is_empty(),
        "mutations advertised inside a locked ancestor: {enabled:?}"
    );
    let before = app.root_project().clone();
    let revision = app.doc.editor.revision();
    for command in mutations {
        command.execute(&mut app, &ctx);
    }
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.revision(), revision);
}
