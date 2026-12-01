use super::*;
use crate::{document::Document, ui::captions};
use ct_model::{
    Clip, ClipSource, Group, Project,
    captions::{CaptionFade, CaptionFormat, CaptionTrack},
};
use egui::Context;

mod gui;
mod palette;

const ORIGINAL: &str =
    "\u{feff}WEBVTT\r\n\r\nsource-id\r\n00:01.000 --> 00:03.000 align:start\r\nMMMM\r\n";
fn ms(value: i64) -> Time {
    Time::from_millis(value)
}
fn project() -> (Project, CaptionId) {
    let mut project = Project::default();
    project.settings.canvas = [640, 360];
    project.settings.background = [0, 0, 0, 255];
    project.timeline.captions = CaptionTrack::parse(ORIGINAL, CaptionFormat::WebVtt).unwrap();
    let cue = &mut project.timeline.captions.cues[0];
    let id = cue.id;
    cue.typewriter = Some(CaptionTypewriter::preset(ms(2000)));
    cue.fade = Some(CaptionFade::with_durations(ms(2000), Time::ZERO, Time::ZERO).unwrap());
    cue.style.background = None;
    cue.style.text.size = 36.0;
    cue.style.margin = 24.0;
    project
        .timeline
        .captions
        .add(ms(3000), ms(4000), "Unchanged neighbor".into());
    (project, id)
}
fn setup() -> (Context, EditorApp, CaptionId) {
    let ctx = Context::default();
    let (project, id) = project();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    app.doc = Document::new(project, None);
    app.settings.show_tools = true;
    app.state.active_tool = crate::ui::tools::Tool::Captions;
    captions::select(&mut app, Some(id));
    (ctx, app, id)
}
fn snapshot(app: &EditorApp) -> (Project, u64, u64, Option<u64>, Option<u64>, bool, bool) {
    (
        app.root_project().clone(),
        app.doc.editor.revision(),
        app.doc.editor.identity_epoch(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
        app.has_open_live_edit(),
    )
}

#[test]
fn explicit_duration_apply_touches_only_reveal_and_is_one_undo_while_zero_is_instant() {
    let (_, mut app, id) = setup();
    let before = snapshot(&app);
    assert!(open(&mut app, id));
    assert_eq!(value(&app), Some(ms(400)));
    let duration = ms(1200) + Time(7);
    assert!(set_duration(&mut app, duration));
    assert_eq!(snapshot(&app), before);
    assert!(apply(&mut app));
    let mut expected = before.0.clone();
    expected.timeline.captions.cue_mut(id).unwrap().typewriter =
        Some(CaptionTypewriter::with_reveal_duration(ms(2000), duration).unwrap());
    assert_eq!(app.root_project(), &expected);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before.0);
    assert!(!app.doc.editor.can_undo());
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &expected);
    assert_eq!(
        app.project()
            .timeline
            .captions
            .export(CaptionFormat::WebVtt),
        before.0.timeline.captions.export(CaptionFormat::WebVtt)
    );
    assert!(open(&mut app, id));
    assert!(set_duration(&mut app, Time::ZERO));
    assert!(apply(&mut app));
    assert_eq!(
        app.project()
            .timeline
            .captions
            .cue(id)
            .unwrap()
            .typewriter
            .as_ref()
            .unwrap()
            .progress_at(Time::ZERO),
        1.0
    );
    let saved = app.root_project().to_json(None).unwrap();
    assert_eq!(
        Project::from_json(&saved, None).unwrap(),
        *app.root_project()
    );
}

#[test]
fn canonical_noop_does_not_end_unrelated_typing_and_custom_cancel_preserves_exact_curve() {
    let (_, mut app, id) = setup();
    assert!(open(&mut app, id));
    app.edit_project_live("Unchanged current typing", |_| Ok(()));
    let before = snapshot(&app);
    assert!(apply(&mut app));
    assert_eq!(snapshot(&app), before);
    assert!(app.has_open_live_edit());
    app.finish_live_edit();
    assert!(!app.doc.editor.can_undo());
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
            .shift(Time(-1))
    });
    let custom = snapshot(&app);
    assert!(open(&mut app, id));
    assert!(
        app.state
            .timeline
            .captions
            .typewriter_duration
            .as_ref()
            .unwrap()
            .custom
    );
    assert!(!set_duration(&mut app, Time(-1)));
    assert!(!set_duration(&mut app, ms(2000) + Time(1)));
    cancel(&mut app);
    assert_eq!(snapshot(&app), custom);
    assert!(open(&mut app, id));
    assert!(apply(&mut app));
    assert_eq!(
        app.project()
            .timeline
            .captions
            .cue(id)
            .unwrap()
            .typewriter
            .as_ref()
            .unwrap()
            .reveal_duration(ms(2000)),
        Some(ms(400))
    );
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &custom.0);
}

#[test]
fn selection_owner_revision_pending_locks_and_hidden_lifecycle_refuse_without_finishing_typing() {
    for variant in 0..7 {
        let (_, mut app, id) = setup();
        assert!(open(&mut app, id));
        assert!(set_duration(&mut app, ms(900)));
        match variant {
            0 => {
                let other = app.project().timeline.captions.cues[1].id;
                captions::select(&mut app, Some(other));
                captions::select(&mut app, Some(id));
            }
            1 => app.doc.editor = app.doc.editor.clone(),
            2 => {
                app.edit("Intervening text", |p| {
                    p.timeline.captions.cue_mut(id).unwrap().text.push('!');
                    Ok(())
                })
                .unwrap();
                assert!(app.doc.editor.undo());
            }
            3 => app.state.pending = Some(crate::app::Pending::Quit),
            4 => app.doc = Document::new(app.root_project().clone(), None),
            5 => {
                app.settings.show_tools = false;
                sync(&mut app);
                app.settings.show_tools = true;
            }
            _ => {
                app.state.active_tool = crate::ui::tools::Tool::Media;
                sync(&mut app);
                app.state.active_tool = crate::ui::tools::Tool::Captions;
            }
        }
        app.edit_project_live("Current empty typing", |_| Ok(()));
        let before = snapshot(&app);
        assert!(!apply(&mut app), "variant{variant}");
        assert_eq!(snapshot(&app), before);
        assert!(app.state.timeline.captions.typewriter_duration.is_none());
    }
    let (_, mut app, id) = setup();
    let child = app.project().timeline.clone();
    let mut root = Project::default();
    let group = root
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(4000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(ms(4000)),
            ),
        )
        .unwrap();
    app.doc = Document::new(root, None);
    assert!(app.doc.editor.focus(vec![group]));
    assert!(open(&mut app, id));
    assert!(app.doc.editor.focus(Vec::new()));
    assert!(app.doc.editor.focus(vec![group]));
    let before = snapshot(&app);
    assert!(!apply(&mut app));
    assert_eq!(snapshot(&app), before);
    assert!(open(&mut app, id));
    app.doc
        .editor
        .apply_untracked(|p| p.timeline.tracks[0].locked = true);
    // Focused track locks do not own the caption lane. Lock the actual ancestor.
    assert!(app.doc.editor.focus(Vec::new()));
    app.doc
        .editor
        .apply_untracked(|p| p.timeline.tracks[0].locked = true);
    assert!(app.doc.editor.focus(vec![group]));
    cancel(&mut app);
    assert!(!open(&mut app, id));
    assert!(!apply(&mut app));
}
