use super::*;
use crate::document::Document;
use ct_model::{Clip, ClipSource, Group, Project};
use egui::Context;

mod lifecycle;
mod owner;
mod palette;
mod values;

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

fn setup() -> (Context, EditorApp, CaptionId) {
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    let mut project = Project::default();
    let id = project
        .timeline
        .captions
        .add(ms(1_000), ms(3_000), "Keep exact text".into());
    let cue = project.timeline.captions.cue_mut(id).unwrap();
    cue.fade = Some(CaptionFade::preset(ms(2_000)));
    cue.style.text.bold = true;
    cue.style.text.color = [29, 63, 127, 255];
    cue.identifier = Some("original cue identifier".into());
    cue.settings = "align:start".into();
    project
        .timeline
        .captions
        .add(ms(3_000), ms(4_000), "Untouched cue".into());
    app.doc = Document::new(project, None);
    super::super::select(&mut app, Some(id));
    (ctx, app, id)
}

fn cue(app: &EditorApp, id: CaptionId) -> &ct_model::captions::Caption {
    app.project()
        .timeline
        .captions
        .cues
        .iter()
        .find(|cue| cue.id == id)
        .unwrap()
}

fn history(app: &EditorApp) -> (Project, u64, Option<u64>, Option<u64>, bool) {
    (
        app.root_project().clone(),
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    )
}

fn paint(ctx: &Context, app: &mut EditorApp, id: CaptionId) {
    ctx.run_ui(Default::default(), |ui| show(ui, app, id))
        .drop_without_applying_deltas();
}

fn grouped(app: &mut EditorApp, locked: bool) -> ClipId {
    let mut root = Project::default();
    root.timeline.add_track(0);
    let child = app.project().timeline.clone();
    let group = root
        .timeline
        .insert_clip(
            0,
            Clip::new(
                ms(10_000),
                ms(4_000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(ms(4_000)),
            ),
        )
        .unwrap();
    root.timeline.tracks[0].locked = locked;
    root.timeline
        .captions
        .add(ms(10_000), ms(11_000), "Outer cue".into());
    app.doc = Document::new(root, None);
    assert!(app.doc.editor.focus(vec![group]));
    group
}
