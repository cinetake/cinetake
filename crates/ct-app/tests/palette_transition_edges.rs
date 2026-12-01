//! Transition-edge operations are separately discoverable from the both-edge preset.
use ct_app::ui::transitions::commands::Command;
use ct_app::{EditorApp, palette_commands, settings::Settings, ui};
use ct_model::animation::Easing;
use ct_model::transition::{Direction, Transition, TransitionKind};
use ct_model::{Clip, ClipId, ClipSource, Edge, Group, Time, Timeline};

#[path = "palette_transition_edges/parity.rs"]
mod parity;

static LANGUAGE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn english() -> std::sync::MutexGuard<'static, ()> {
    let guard = LANGUAGE.lock().unwrap_or_else(|error| error.into_inner());
    ct_i18n::set_language(ct_i18n::Language::English);
    guard
}

fn source() -> Clip {
    let mut clip = Clip::new(
        Time::from_seconds(2.0),
        Time::from_seconds(10.0),
        ClipSource::Color([25, 110, 205, 255]),
        Time::ZERO,
        None,
    );
    clip.transitions.start = Some(Transition {
        kind: TransitionKind::Slide(Direction::Up),
        duration: Time::from_millis(750),
        easing: Some(Easing::EaseIn),
    });
    clip.transitions.end = Some(Transition {
        kind: TransitionKind::PageFlip(Direction::Down),
        duration: Time::from_millis(1250),
        easing: Some(Easing::EaseOut),
    });
    clip
}

fn app(source: Clip) -> (egui::Context, EditorApp, ClipId) {
    let ctx = egui::Context::default();
    let mut app = EditorApp::new(
        &ctx,
        Settings {
            language: Some(ct_i18n::Language::English),
            ..Settings::default()
        },
        None,
        None,
    );
    let id = app
        .edit("Fixture", |project| project.timeline.insert_clip(0, source))
        .unwrap();
    app.state.selection = vec![id];
    (ctx, app, id)
}

fn registered(command: Command) -> palette_commands::Command {
    let matches: Vec<_> = palette_commands::all()
        .into_iter()
        .filter(|entry| entry.label() == command.label())
        .collect();
    assert_eq!(
        matches.len(),
        1,
        "unique named edge command: {}",
        command.label()
    );
    matches[0]
}

fn edge(clip: &Clip, edge: Edge) -> Option<Transition> {
    match edge {
        Edge::Start => clip.transitions.start,
        Edge::End => clip.transitions.end,
    }
}

fn set_edge(clip: &mut Clip, edge: Edge, transition: Option<Transition>) {
    match edge {
        Edge::Start => clip.transitions.start = transition,
        Edge::End => clip.transitions.end = transition,
    }
}

fn opposite(edge: Edge) -> Edge {
    match edge {
        Edge::Start => Edge::End,
        Edge::End => Edge::Start,
    }
}

#[test]
fn each_edge_exposes_kind_and_removal_without_an_ambiguous_selected_side() {
    let _language = english();
    let ctx = egui::Context::default();
    let _app = EditorApp::new(
        &ctx,
        Settings {
            language: Some(ct_i18n::Language::English),
            ..Settings::default()
        },
        None,
        None,
    );
    let labels: Vec<_> = palette_commands::all()
        .into_iter()
        .map(|command| command.label())
        .collect();
    let missing: Vec<_> = [
        "Start transition: Fade",
        "End transition: Fade",
        "Remove start transition",
        "Remove end transition",
    ]
    .into_iter()
    .filter(|name| !labels.iter().any(|label| label == name))
    .collect();
    assert!(
        missing.is_empty(),
        "transition edge controls missing from palette: {missing:?}"
    );
    // This visible inventory is deliberately independent of Command::all().
    for edge in ["Start", "End"] {
        for kind in [
            "Fade",
            "Through black",
            "Through white",
            "Slide",
            "Push",
            "Wipe",
            "Zoom",
            "Iris",
            "Blur dissolve",
            "Cube",
            "Page flip",
        ] {
            let expected = format!("{edge} transition: {kind}");
            assert_eq!(
                labels.iter().filter(|label| **label == expected).count(),
                1,
                "{expected}"
            );
        }
    }
}

#[test]
fn adding_an_absent_edge_uses_defaults_and_repeating_the_same_kind_is_noop() {
    let _language = english();
    for side in [Edge::Start, Edge::End] {
        let mut clip = source();
        set_edge(&mut clip, side, None);
        let preserved = edge(&clip, opposite(side));
        let (ctx, mut app, id) = app(clip);
        let before = app.project().clone();
        let history = app.doc.editor.undo_id();
        let command = registered(Command::Kind(side, TransitionKind::Wipe(Direction::Right)));
        assert!(command.enabled(&app));
        command.execute(&mut app, &ctx);
        let clip = app.project().timeline.clip(id).unwrap();
        assert_eq!(
            edge(clip, side),
            Some(Transition {
                kind: TransitionKind::Wipe(Direction::Right),
                duration: ct_model::transition::DEFAULT_TRANSITION,
                easing: None,
            })
        );
        assert_eq!(edge(clip, opposite(side)), preserved);
        let changed = app.project().clone();
        let changed_history = app.doc.editor.undo_id();
        command.execute(&mut app, &ctx);
        assert_eq!(app.project(), &changed);
        assert_eq!(app.doc.editor.undo_id(), changed_history);
        assert!(app.doc.editor.undo());
        assert_eq!(app.project(), &before);
        assert_eq!(app.doc.editor.undo_id(), history);
        assert!(app.doc.editor.redo());
        assert_eq!(app.project(), &changed);
    }
}

#[test]
fn edge_commands_reject_missing_ambiguous_incompatible_and_locked_targets() {
    let _language = english();
    for case in ["missing", "multiple", "audio", "track", "ancestor"] {
        let mut clip = source();
        if case == "audio" {
            clip.source = ClipSource::Media {
                media: ct_model::MediaId(1),
                video_stream: None,
                audio_stream: Some(0),
            };
        }
        let (ctx, mut app, id) = app(clip);
        match case {
            "missing" => app.state.selection.clear(),
            "multiple" => {
                let other = app
                    .edit("Other fixture", |project| {
                        project.timeline.insert_clip(1, source())
                    })
                    .unwrap();
                app.state.selection.push(other);
            }
            "track" => {
                app.edit("Lock fixture", |project| {
                    project.timeline.tracks[0].locked = true;
                    Ok(())
                });
            }
            "ancestor" => {
                let group = app
                    .edit("Group fixture", |project| {
                        let child =
                            std::mem::replace(&mut project.timeline, Timeline::with_tracks(1));
                        let group = project.timeline.insert_clip(
                            0,
                            Clip::new(
                                Time::ZERO,
                                Time::from_seconds(12.0),
                                ClipSource::Group(Box::new(Group::new(child))),
                                Time::ZERO,
                                Some(Time::from_seconds(12.0)),
                            ),
                        )?;
                        project.timeline.tracks[0].locked = true;
                        Ok(group)
                    })
                    .unwrap();
                assert!(app.doc.editor.focus(vec![group]));
                app.state.selection = vec![id];
            }
            _ => {}
        }
        let before = app.root_project().clone();
        let history = app.doc.editor.undo_id();
        for command in Command::all() {
            let command = registered(command);
            assert!(!command.enabled(&app), "{case}: {}", command.label());
            command.execute(&mut app, &ctx);
        }
        assert_eq!(app.root_project(), &before, "{case}");
        assert_eq!(app.doc.editor.undo_id(), history, "{case}");
    }
}
