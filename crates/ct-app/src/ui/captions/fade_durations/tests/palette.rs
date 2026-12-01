//! Find by stable ID so missing registrations fail in the executable baseline.
use super::*;
use crate::palette_commands::{self, Command};
use crate::ui::captions;

fn command(id: &str) -> Command {
    let mut matches = palette_commands::all()
        .into_iter()
        .filter(|c| c.stable_id() == id);
    let result = matches
        .next()
        .unwrap_or_else(|| panic!("missing caption palette command {id}"));
    assert!(matches.next().is_none(), "duplicate {id}");
    result
}

#[test]
fn repeated_open_and_enable_preserve_a_custom_curve_and_unapplied_draft() {
    let (ctx, mut app, id) = setup();
    app.edit("Generated custom curve", |p| {
        p.timeline
            .captions
            .cue_mut(id)
            .unwrap()
            .fade
            .as_mut()
            .unwrap()
            .shift(Time(7));
        Ok(())
    })
    .unwrap();
    let before = history(&app);
    let enable = command("caption.fade.enable");
    let durations = command("caption.fade.durations");
    assert!(!enable.enabled(&app));
    enable.execute(&mut app, &ctx);
    assert!(durations.enabled(&app));
    durations.execute(&mut app, &ctx);
    assert!(set_edge(&mut app, Edge::Entry, Time(321)));
    let edited = values(&app).unwrap();
    durations.execute(&mut app, &ctx);
    assert_eq!(values(&app), Some(edited));
    assert_eq!(history(&app), before);
}

#[test]
fn clear_in_a_focused_group_preserves_same_id_root_cue_and_owns_one_undo() {
    let (ctx, mut app, id) = setup();
    let group = grouped(&mut app, false);
    assert_eq!(app.root_project().timeline.captions.cues[0].id, id);
    assert!(open(&mut app, id));
    let before = app.root_project().clone();
    let history = app.doc.editor.undo_id();
    let mut expected = before.clone();
    let at = expected.timeline.find(group).unwrap();
    let ClipSource::Group(child) = &mut expected.timeline.tracks[at.track].clips[at.index].source
    else {
        unreachable!()
    };
    child.timeline.captions.cue_mut(id).unwrap().fade = None;
    let clear = command("caption.fade.clear");
    assert!(clear.enabled(&app));
    clear.execute(&mut app, &ctx);
    assert!(app.state.caption_fade.is_none());
    assert_eq!(app.root_project(), &expected);
    assert!(!clear.enabled(&app));
    let after = app.doc.editor.undo_id();
    clear.execute(&mut app, &ctx);
    assert_eq!(app.doc.editor.undo_id(), after);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), history);
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &expected);
}

#[test]
fn no_selection_wrong_concrete_id_and_locked_ancestor_refuse_model_and_draft_edits() {
    let (ctx, mut app, id) = setup();
    let other = app.project().timeline.captions.cues[1].id;
    let before = history(&app);
    let enable = command("caption.fade.enable");
    let Command::Caption(underlying) = enable else {
        unreachable!()
    };
    assert!(!underlying.enabled_for(&app, other));
    underlying.execute_for(&mut app, other);
    assert_eq!(history(&app), before);
    for locked in [false, true] {
        if locked {
            grouped(&mut app, true);
            captions::select(&mut app, Some(id));
        } else {
            captions::select(&mut app, None);
        }
        let before = history(&app);
        for name in [
            "caption.fade.enable",
            "caption.fade.clear",
            "caption.fade.durations",
        ] {
            let command = command(name);
            assert!(!command.enabled(&app), "{name}");
            command.execute(&mut app, &ctx);
            assert!(app.state.caption_fade.is_none());
            assert_eq!(history(&app), before);
        }
        if locked {
            // A cue without a fade is eligible for Enable in an editable scope.
            captions::select(&mut app, Some(other));
            assert!(!enable.enabled(&app));
            enable.execute(&mut app, &ctx);
            assert_eq!(history(&app), before);
        }
    }
}
