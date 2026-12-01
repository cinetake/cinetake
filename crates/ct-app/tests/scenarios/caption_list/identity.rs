use super::*;

pub(super) fn run() {
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    ct_app::ui::captions::import_text(
        app(&mut h),
        "WEBVTT\n\nfirst\n00:02.000 --> 00:03.000\nFirst stored cue\n\n\
         second\n00:04.000 --> 00:05.000\nSecond stored cue\n",
        CaptionFormat::WebVtt,
    )
    .unwrap();
    app(&mut h).state.active_tool = Tool::Captions;
    app(&mut h).settings.show_tools = true;
    h.run_idle();
    let ids: Vec<_> = app(&mut h)
        .project()
        .timeline
        .captions
        .cues
        .iter()
        .map(|cue| cue.id)
        .collect();
    let first = label(&mut h, ids[0]);
    let second = label(&mut h, ids[1]);
    assert!(painted_row(&h, &first).is_some() && painted_row(&h, &second).is_some());
    h.get_by_role_and_label(Role::Button, &second).click();
    h.run_idle();
    assert_eq!(app(&mut h).state.timeline.captions.selected, Some(ids[1]));
    let first_node = h
        .get_by_role_and_label(Role::Button, &first)
        .accesskit_node()
        .id();
    let second_node = h
        .get_by_role_and_label(Role::Button, &second)
        .accesskit_node()
        .id();
    assert_ne!(first_node, second_node);
    let before = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();

    let start_label = tr("cap-start");
    h.get_by_role_and_label(Role::SpinButton, &start_label)
        .scroll_to_me();
    h.run_idle();
    let (target_node, target_tree) = h
        .get_by_role_and_label(Role::SpinButton, &start_label)
        .accesskit_node()
        .locate();
    h.event(egui::Event::AccessKitActionRequest(
        egui::accesskit::ActionRequest {
            target_node,
            target_tree,
            action: egui::accesskit::Action::SetValue,
            data: Some(egui::accesskit::ActionData::NumericValue(1.0)),
        },
    ));
    h.run_idle();
    app(&mut h).finish_live_edit();
    let changed = app(&mut h).root_project().clone();
    assert_eq!(changed.timeline.captions.cues[0].id, ids[1]);
    assert_eq!(
        changed.timeline.captions.cues[0].start,
        Time::from_seconds(1.0)
    );
    assert_eq!(
        changed.timeline.captions.cues[0].end,
        Time::from_seconds(5.0)
    );
    let moved_label = label(&mut h, ids[1]);
    assert!(painted_row(&h, &moved_label).is_some() && painted_row(&h, &first).is_some());
    assert_eq!(
        h.get_by_role_and_label(Role::Button, &moved_label)
            .accesskit_node()
            .id(),
        second_node,
        "a caption row must keep its runtime widget identity when its sorted index changes"
    );
    assert_eq!(
        h.get_by_role_and_label(Role::Button, &first)
            .accesskit_node()
            .id(),
        first_node,
        "the displaced neighbor must also keep its own widget identity"
    );

    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert!(app(&mut h).root_project() == &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    assert_eq!(
        h.get_by_role_and_label(Role::Button, &second)
            .accesskit_node()
            .id(),
        second_node
    );
    assert_eq!(
        h.get_by_role_and_label(Role::Button, &first)
            .accesskit_node()
            .id(),
        first_node
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert!(app(&mut h).root_project() == &changed);
    assert_eq!(
        h.get_by_role_and_label(Role::Button, &moved_label)
            .accesskit_node()
            .id(),
        second_node
    );
    assert_eq!(
        h.get_by_role_and_label(Role::Button, &first)
            .accesskit_node()
            .id(),
        first_node
    );
}

fn label(h: &mut Harness<'static, Option<EditorApp>>, id: CaptionId) -> String {
    let cue = app(h).project().timeline.captions.cue(id).unwrap().clone();
    format!("{} · {}", cue.start.timecode(app(h).frame_rate()), cue.text)
}
