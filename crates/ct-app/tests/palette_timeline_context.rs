//! Context-menu eligibility must match the target's lock and current selection.
use ct_app::{EditorApp, actions::Action, settings::Settings, ui};
use ct_model::{Clip, ClipId, ClipSource, Group, Time, Timeline};
use egui::{Modifiers, PointerButton, Pos2};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};

type Ui = Harness<'static, Option<EditorApp>>;

fn harness() -> Ui {
    let mut h = Harness::builder()
        .with_size(egui::vec2(1440.0, 900.0))
        .build_ui_state(
            |ui, state: &mut Option<EditorApp>| {
                state
                    .get_or_insert_with(|| {
                        EditorApp::new(
                            ui.ctx(),
                            Settings {
                                language: Some(ct_i18n::Language::English),
                                ..Settings::default()
                            },
                            None,
                            None,
                        )
                    })
                    .show(ui);
            },
            None,
        );
    h.run();
    h
}

fn app(h: &mut Ui) -> &mut EditorApp {
    h.state_mut().as_mut().unwrap()
}

fn shape() -> Clip {
    Clip::new(
        Time::ZERO,
        Time::from_seconds(4.0),
        ClipSource::Color([20, 120, 220, 255]),
        Time::ZERO,
        None,
    )
}

fn group(timeline: Timeline) -> Clip {
    Clip::new(
        Time::ZERO,
        Time::from_seconds(4.0),
        ClipSource::Group(Box::new(Group::new(timeline))),
        Time::ZERO,
        Some(Time::from_seconds(4.0)),
    )
}

fn fixture(h: &mut Ui, ancestor: bool) -> ClipId {
    let (outer, selected) = app(h)
        .edit("Locked fixture", |project| {
            let mut inside = Timeline::with_tracks(1);
            inside.insert_clip(0, shape())?;
            let mut middle = Timeline::with_tracks(2);
            let selected = middle.insert_clip(0, group(inside))?;
            if ancestor {
                let outer = project.timeline.insert_clip(0, group(middle))?;
                Ok((Some(outer), selected))
            } else {
                project.timeline = middle;
                Ok((None, selected))
            }
        })
        .unwrap();
    if let Some(outer) = outer {
        ui::groups::open(app(h), outer);
    }
    app(h).edit_root("Lock owner", |project| {
        project.timeline.tracks[0].locked = true;
        Ok(())
    });
    app(h).state.selection = vec![selected];
    app(h).state.playhead = Time::from_seconds(2.0);
    h.run_steps(3);
    h.run();
    selected
}

fn popup(h: &mut Ui, point: Pos2) {
    h.hover_at(point);
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: point,
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.step();
    }
    h.run();
}

fn point(h: &mut Ui, track: usize) -> Pos2 {
    let app = app(h);
    app.state.timeline.screen_pos(
        Time::from_seconds(2.0),
        track,
        app.project().timeline.tracks.len(),
    )
}

fn label(action: Action) -> String {
    format!("{}  {}", action.icon(), action.label())
}

fn locked_clip_menu(ancestor: bool) {
    let mut h = harness();
    let selected = fixture(&mut h, ancestor);
    let before = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    let target = point(&mut h, 0);
    popup(&mut h, target);
    for action in [
        Action::Cut,
        Action::Delete,
        Action::RippleDelete,
        Action::Split,
        Action::GroupSelection,
        Action::Ungroup,
    ] {
        let menu_disabled = h
            .get_by_role_and_label(egui::accesskit::Role::Button, &label(action))
            .accesskit_node()
            .is_disabled();
        let palette_disabled =
            !ct_app::palette_commands::Command::Action(action).enabled(app(&mut h));
        assert_eq!(
            (menu_disabled, palette_disabled),
            (true, true),
            "menu and palette {action:?}: ancestor={ancestor}"
        );
    }
    for action in [Action::Copy, Action::OpenGroup] {
        assert!(
            !h.get_by_role_and_label(egui::accesskit::Role::Button, &label(action))
                .accesskit_node()
                .is_disabled(),
            "read-only {action:?} remains available"
        );
    }
    h.get_by_role_and_label(egui::accesskit::Role::Button, &label(Action::Copy))
        .click();
    h.run();
    assert!(app(&mut h).state.clipboard.is_some());
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    popup(&mut h, target);
    h.get_by_role_and_label(egui::accesskit::Role::Button, &label(Action::OpenGroup))
        .click();
    h.run();
    assert_eq!(app(&mut h).doc.editor.path().last(), Some(&selected));
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
}

#[test]
fn locally_locked_clip_context_disables_mutation_but_retains_copy_and_group_navigation() {
    locked_clip_menu(false);
}

#[test]
fn ancestor_locked_clip_context_disables_mutation_but_retains_copy_and_group_navigation() {
    locked_clip_menu(true);
}

#[test]
fn ancestor_locked_empty_lane_disables_add_track_without_editing_history() {
    let mut h = harness();
    fixture(&mut h, true);
    let before = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    let target = point(&mut h, 1);
    popup(&mut h, target);
    assert!(
        h.get_by_role_and_label(egui::accesskit::Role::Button, &label(Action::AddTrack))
            .accesskit_node()
            .is_disabled()
    );
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
}

#[test]
fn unlocked_context_split_keeps_the_existing_multi_selection_in_one_undo() {
    let mut h = harness();
    let ids = app(&mut h)
        .edit("Two clips", |project| {
            Ok(vec![
                project.timeline.insert_clip(0, shape())?,
                project.timeline.insert_clip(1, shape())?,
            ])
        })
        .unwrap();
    app(&mut h).state.selection = ids;
    app(&mut h).state.playhead = Time::from_seconds(2.0);
    h.run_steps(3);
    h.run();
    let before = app(&mut h).project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    let target = point(&mut h, 0);
    popup(&mut h, target);
    let split_label = label(Action::Split);
    let split = h.get_by_role_and_label(egui::accesskit::Role::Button, &split_label);
    assert!(!split.accesskit_node().is_disabled());
    split.click();
    h.run();
    for track in &app(&mut h).project().timeline.tracks {
        assert_eq!(track.clips.len(), 2);
    }
    app(&mut h).state.run(Action::Undo);
    h.run();
    assert_eq!(app(&mut h).project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
}

#[path = "palette_timeline_context/selection.rs"]
mod selection;
