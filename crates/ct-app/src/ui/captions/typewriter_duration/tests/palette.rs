//! Keyboard access to the existing duration draft; no new persisted channel.
use super::*;
use crate::{
    palette_commands::{self, Command},
    ui::tools::Tool,
};
use egui::{Key, Modifiers, Rect, accesskit::Role, epaint::Shape};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};

fn command() -> Command {
    let mut commands = palette_commands::all()
        .into_iter()
        .filter(|command| command.stable_id() == "caption.typewriter.duration");
    let command = commands.next().expect("duration palette command");
    assert!(commands.next().is_none(), "duration command is unique");
    command
}

#[test]
fn palette_retains_current_draft_but_reopens_hidden_draft_with_fresh_accepted_values() {
    let (ctx, mut app, id) = setup();
    app.doc.editor.apply_untracked(|project| {
        project
            .timeline
            .captions
            .cue_mut(id)
            .unwrap()
            .typewriter
            .as_mut()
            .unwrap()
            .reveal
            .shift(Time(7))
    });
    let before = snapshot(&app);
    let command = command();
    assert!(command.enabled(&app));
    command.execute(&mut app, &ctx);
    assert!(set_duration(&mut app, ms(923)));
    command.execute(&mut app, &ctx);
    assert_eq!(value(&app), Some(ms(923)));
    assert!(
        app.state
            .timeline
            .captions
            .typewriter_duration
            .as_ref()
            .unwrap()
            .custom
    );
    assert_eq!(snapshot(&app), before, "opening is draft-only");

    app.settings.show_tools = false;
    app.state.active_tool = Tool::Media;
    sync(&mut app);
    assert!(app.state.timeline.captions.typewriter_duration.is_none());
    assert!(
        command.enabled(&app),
        "hidden tools do not disable the command"
    );
    command.execute(&mut app, &ctx);
    assert!(app.settings.show_tools);
    assert_eq!(app.state.active_tool, Tool::Captions);
    assert_eq!(value(&app), Some(ms(400)), "hidden draft was retired");
    cancel(&mut app);
    assert_eq!(snapshot(&app), before, "original custom curve is unchanged");

    captions::select(&mut app, None);
    assert!(!command.enabled(&app));
    command.execute(&mut app, &ctx);
    assert!(app.state.timeline.captions.typewriter_duration.is_none());
    captions::select(&mut app, Some(id));
    app.state.pending = Some(crate::app::Pending::Quit);
    assert!(!command.enabled(&app));
    app.state.pending = None;

    let mut root = Project::default();
    let group = root
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(4000),
                ClipSource::Group(Box::new(Group::new(app.project().timeline.clone()))),
                Time::ZERO,
                Some(ms(4000)),
            ),
        )
        .unwrap();
    root.timeline.tracks[0].locked = true;
    app.doc = Document::new(root, None);
    assert!(app.doc.editor.focus(vec![group]));
    let locked = snapshot(&app);
    assert!(
        !command.enabled(&app),
        "locked ancestor owns the focused cue"
    );
    command.execute(&mut app, &ctx);
    assert!(app.state.timeline.captions.typewriter_duration.is_none());
    assert_eq!(snapshot(&app), locked);
}

fn visible_text_clip(h: &Harness<'_, Option<EditorApp>>, label: &str) -> Option<Rect> {
    fn painted(shape: &Shape, clip: Rect, label: &str) -> bool {
        match shape {
            Shape::Text(text) => {
                text.galley.job.text == label && clip.contains(text.visual_bounding_rect().center())
            }
            Shape::Vec(shapes) => shapes.iter().any(|shape| painted(shape, clip, label)),
            _ => false,
        }
    }
    h.output()
        .shapes
        .iter()
        .find_map(|shape| painted(&shape.shape, shape.clip_rect, label).then_some(shape.clip_rect))
}

#[test]
fn actual_palette_search_enter_from_hidden_media_reveals_duration_apply_and_one_undo() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (project, id) = project();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1440.0, 1000.0))
        .with_pixels_per_point(1.0)
        .build_ui_state(
            |ui, state: &mut Option<EditorApp>| {
                let app = state.get_or_insert_with(|| {
                    let mut app = EditorApp::new_without_playback(
                        ui.ctx(),
                        crate::app::tests::settings(),
                        None,
                        None,
                    );
                    app.doc = Document::new(project.clone(), None);
                    captions::select(&mut app, Some(id));
                    app.state.active_tool = Tool::Media;
                    app.settings.show_tools = false;
                    app.state.playhead = ms(1600);
                    app
                });
                app.show(ui);
            },
            None,
        );
    h.run_steps(20);
    let before = snapshot(h.state().as_ref().unwrap());
    let duration_label = ct_i18n::tr("cap-typewriter-duration");
    assert!(
        h.query_by_role_and_label(Role::SpinButton, &duration_label)
            .is_none()
    );
    let search = command().label();
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_steps(5);
    h.event(egui::Event::Text(search.clone()));
    h.run_steps(5);
    let app = h.state().as_ref().unwrap();
    let palette = app.state.palette.as_ref().expect("real palette is open");
    assert_eq!(palette.query, search);
    let matches = palette_commands::matches_for(app, &search);
    let crate::palette_commands::Entry::Command(selected) = &matches[palette.selected] else {
        panic!("duration is an ordinary palette command")
    };
    assert_eq!(selected.stable_id(), "caption.typewriter.duration");
    h.key_press(Key::Enter);
    h.run_steps(10);
    let app = h.state().as_ref().unwrap();
    assert!(app.state.palette.is_none());
    assert!(app.settings.show_tools);
    assert_eq!(app.state.active_tool, Tool::Captions);
    assert_eq!(app.state.timeline.captions.selected, Some(id));
    assert_eq!(value(app), Some(ms(400)));
    assert_eq!(snapshot(app), before);

    // No test-side ScrollIntoView: the command must reveal the actual field.
    let field = h
        .get_by_role_and_label(Role::SpinButton, &duration_label)
        .rect();
    assert!(
        field.is_positive()
            && h.ctx.viewport_rect().contains_rect(field)
            && visible_text_clip(&h, &duration_label)
                .is_some_and(|clip| clip.contains_rect(field.shrink(0.5))),
        "duration field must be painted inside the drawer after Enter"
    );
    let (node, tree) = h
        .get_by_role_and_label(Role::SpinButton, &duration_label)
        .accesskit_node()
        .locate();
    h.event(egui::Event::AccessKitActionRequest(
        egui::accesskit::ActionRequest {
            target_node: node,
            target_tree: tree,
            action: egui::accesskit::Action::SetValue,
            data: Some(egui::accesskit::ActionData::NumericValue(1200.0)),
        },
    ));
    h.run_steps(5);
    assert_eq!(value(h.state().as_ref().unwrap()), Some(ms(1200)));
    assert_eq!(snapshot(h.state().as_ref().unwrap()), before);
    let apply_label = ct_i18n::tr("cap-typewriter-duration-apply");
    h.get_by_role_and_label(Role::Button, &apply_label).click();
    h.run_steps(10);
    let mut expected = before.0.clone();
    expected.timeline.captions.cue_mut(id).unwrap().typewriter =
        Some(CaptionTypewriter::with_reveal_duration(ms(2000), ms(1200)).unwrap());
    assert_eq!(h.state().as_ref().unwrap().root_project(), &expected);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(10);
    let app = h.state().as_ref().unwrap();
    assert_eq!(app.root_project(), &before.0);
    assert!(!app.doc.editor.can_undo(), "Apply owns exactly one Undo");
}
