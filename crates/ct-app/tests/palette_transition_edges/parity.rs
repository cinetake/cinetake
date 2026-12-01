use super::*;
use egui::accesskit::Role;
use egui_kittest::{Harness, kittest::Queryable};

fn harness(source: Clip) -> Harness<'static, Option<EditorApp>> {
    Harness::builder()
        .with_size(egui::vec2(900.0, 1800.0))
        .build_ui_state(
            move |ui, state: &mut Option<EditorApp>| {
                let app = state.get_or_insert_with(|| {
                    let mut app = EditorApp::new(
                        ui.ctx(),
                        Settings {
                            language: Some(ct_i18n::Language::English),
                            ..Settings::default()
                        },
                        None,
                        None,
                    );
                    let id = app
                        .edit("Fixture", |project| {
                            project.timeline.insert_clip(0, source.clone())
                        })
                        .unwrap();
                    app.state.selection = vec![id];
                    app
                });
                ui::properties::show(ui, app);
            },
            None,
        )
}

fn choose(h: &mut Harness<'static, Option<EditorApp>>, side: Edge, label: &str) {
    let title = if side == Edge::Start {
        "Start transition"
    } else {
        "End transition"
    };
    h.get_by_role_and_label(Role::ComboBox, title)
        .scroll_to_me();
    h.run();
    h.get_by_role_and_label(Role::ComboBox, title).click();
    h.run();
    h.get_by_role_and_label(Role::Button, label).scroll_to_me();
    h.run();
    h.get_by_role_and_label(Role::Button, label).click();
    h.run();
}

#[test]
fn each_edge_kind_matches_its_visible_picker_and_preserves_other_parameters() {
    let _language = english();
    for side in [Edge::Start, Edge::End] {
        for kind in TransitionKind::ALL {
            let mut source = source();
            let mut old = edge(&source, side).unwrap();
            let direction = old.kind.direction().unwrap();
            if old.kind.same_family(kind) {
                old.kind = TransitionKind::Wipe(direction);
                set_edge(&mut source, side, Some(old));
            }
            let other = edge(&source, opposite(side));
            let (ctx, mut direct, id) = app(source.clone());
            let before = direct.project().clone();
            let previous = direct.doc.editor.undo_id();
            registered(Command::Kind(side, kind)).execute(&mut direct, &ctx);
            let expected = direct.project().clone();
            let changed = edge(expected.timeline.clip(id).unwrap(), side).unwrap();
            assert_eq!(changed.kind, kind.with_direction(direction));
            assert_eq!(changed.duration, old.duration);
            assert_eq!(changed.easing, old.easing);
            assert_eq!(
                edge(expected.timeline.clip(id).unwrap(), opposite(side)),
                other
            );
            assert_ne!(&expected, &before);
            assert!(direct.doc.editor.undo());
            assert_eq!(direct.project(), &before);
            assert_eq!(direct.doc.editor.undo_id(), previous);

            let mut h = harness(source);
            h.run();
            let previous = h.state().as_ref().unwrap().doc.editor.undo_id();
            choose(
                &mut h,
                side,
                &ct_i18n::tr(ui::transitions::kind_label(kind)),
            );
            let actual = h.state_mut().as_mut().unwrap();
            assert_eq!(actual.project(), &expected, "{side:?}: {kind:?}");
            assert!(actual.doc.editor.undo());
            assert_eq!(actual.project(), &before);
            assert_eq!(actual.doc.editor.undo_id(), previous);
            assert!(actual.doc.editor.redo());
            assert_eq!(actual.project(), &expected);
        }
    }
}

#[test]
fn removing_each_edge_matches_none_in_the_visible_picker_and_keeps_the_other_edge() {
    let _language = english();
    for side in [Edge::Start, Edge::End] {
        let source = source();
        let other = edge(&source, opposite(side));
        let (ctx, mut direct, id) = app(source.clone());
        let before = direct.project().clone();
        let previous = direct.doc.editor.undo_id();
        let command = registered(Command::Remove(side));
        command.execute(&mut direct, &ctx);
        let expected = direct.project().clone();
        assert_eq!(edge(expected.timeline.clip(id).unwrap(), side), None);
        assert_eq!(
            edge(expected.timeline.clip(id).unwrap(), opposite(side)),
            other
        );
        assert!(!command.enabled(&direct));
        assert!(direct.doc.editor.undo());
        assert_eq!(direct.project(), &before);
        assert_eq!(direct.doc.editor.undo_id(), previous);

        let mut h = harness(source);
        h.run();
        let previous = h.state().as_ref().unwrap().doc.editor.undo_id();
        choose(&mut h, side, "None");
        let actual = h.state_mut().as_mut().unwrap();
        assert_eq!(actual.project(), &expected);
        assert!(actual.doc.editor.undo());
        assert_eq!(actual.project(), &before);
        assert_eq!(actual.doc.editor.undo_id(), previous);
    }
}
