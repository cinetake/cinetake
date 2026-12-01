//! Opening a region editor must give its handles ownership of the canvas.
use super::*;
use ui::{
    canvas::CanvasMode, cursor_edit::CursorEdit, motion_canvas::MotionEdit,
    visual_fx::commands::Command,
};

#[derive(Clone, Copy)]
enum PreviousEditor {
    Pan,
    Crop,
    Cursor,
    Path,
}

fn prepare(app: &mut EditorApp, id: ClipId, previous: PreviousEditor) {
    match previous {
        PreviousEditor::Pan => ui::canvas::set_mode(app, CanvasMode::Pan),
        PreviousEditor::Crop => ui::canvas::set_mode(app, CanvasMode::Crop),
        PreviousEditor::Cursor => {
            app.state.canvas.cursor_edit = Some(CursorEdit {
                clip: id,
                selected: Time::ZERO,
                anchor: None,
            });
        }
        PreviousEditor::Path => app.state.canvas.motion_edit = Some(MotionEdit::Draw(id)),
    }
}

fn opens_region(previous: PreviousEditor) {
    let _language = english();
    let mut source = clip(false);
    source.effects.freeze = Some(Default::default());
    for through_palette in [false, true] {
        let mut h = harness(source.clone());
        h.run();
        let app = h.state_mut().as_mut().unwrap();
        let id = app.state.selection[0];
        prepare(app, id, previous);
        let before = app.root_project().clone();
        let history = app.doc.editor.undo_id();
        let revision = app.doc.editor.revision();
        if through_palette {
            let ctx = h.ctx.clone();
            run_palette(
                h.state_mut().as_mut().unwrap(),
                &ctx,
                &Command::EditFreeze.label(),
            );
        } else {
            h.run();
            h.get_by_label("Edit on canvas").click();
            h.run();
        }
        let app = h.state().as_ref().unwrap();
        assert_eq!(app.state.canvas.region_edit, Some(id));
        assert_eq!(app.state.canvas.mode, CanvasMode::Select);
        assert!(app.state.canvas.cursor_edit.is_none());
        assert!(app.state.canvas.motion_edit.is_none());
        assert_eq!(app.root_project(), &before);
        assert_eq!(app.doc.editor.undo_id(), history);
        assert_eq!(app.doc.editor.revision(), revision);
    }
}

#[test]
fn freeze_canvas_opener_leaves_pan_mode() {
    opens_region(PreviousEditor::Pan);
}

#[test]
fn freeze_canvas_opener_leaves_crop_mode() {
    opens_region(PreviousEditor::Crop);
}

#[test]
fn freeze_canvas_opener_closes_cursor_editor() {
    opens_region(PreviousEditor::Cursor);
}

#[test]
fn freeze_canvas_opener_closes_path_editor() {
    opens_region(PreviousEditor::Path);
}

#[test]
fn freeze_canvas_opener_closes_media_preview_and_pauses_playback() {
    let _language = english();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("preview.ppm");
    let mut image = b"P6\n2 2\n255\n".to_vec();
    image.extend_from_slice(&[255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255]);
    std::fs::write(&path, image).unwrap();
    let mut source = clip(false);
    source.effects.freeze = Some(Default::default());
    let (ctx, mut app, id) = app_fixture(source);
    app.edit("Preview fixture", |project| {
        project.media.push(ct_model::MediaItem {
            id: MediaId(99),
            name: "Preview".into(),
            info: ct_media::probe(&path).unwrap(),
            path,
            cursor: None,
            provenance: None,
        });
        Ok(())
    });
    app.media.reset_for(&app.project().clone());
    app.open_preview(&ctx, MediaId(99));
    assert!(app.preview.is_some(), "a real image owns the media preview");
    app.state.preview_time = Some(Time::ZERO);
    app.player.play();
    assert!(app.player.is_playing());
    let before = app.root_project().clone();
    let history = app.doc.editor.undo_id();
    run_palette(&mut app, &ctx, &Command::EditFreeze.label());
    assert!(app.preview.is_none());
    assert!(app.state.preview_time.is_none());
    assert!(!app.player.is_playing());
    assert_eq!(app.state.canvas.region_edit, Some(id));
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), history);
    drop(app);
}

#[test]
fn freeze_canvas_opener_seeks_inside_the_clip_without_editing_it() {
    let _language = english();
    for playhead in [Time::ZERO, Time::from_seconds(9.0)] {
        let mut source = clip(false);
        source.effects.freeze = Some(Default::default());
        let (ctx, mut app, id) = app_fixture(source);
        app.state.playhead = playhead;
        let before = app.root_project().clone();
        let history = app.doc.editor.undo_id();
        run_palette(&mut app, &ctx, &Command::EditFreeze.label());
        let clip = app.project().timeline.clip(id).unwrap();
        assert!(clip.contains(app.shown_time()));
        assert_eq!(
            app.state.playhead,
            playhead.clamp(clip.start, clip.end() - Time(1))
        );
        assert_eq!(app.root_project(), &before);
        assert_eq!(app.doc.editor.undo_id(), history);
    }
}

#[test]
fn freeze_canvas_opener_can_reopen_an_editor_hidden_by_the_playhead() {
    let _language = english();
    let mut source = clip(false);
    source.effects.freeze = Some(Default::default());
    let (ctx, mut app, id) = app_fixture(source);
    app.state.canvas.region_edit = Some(id);
    app.state.playhead = Time::from_seconds(9.0);
    let before = app.root_project().clone();
    let history = app.doc.editor.undo_id();
    run_palette(&mut app, &ctx, &Command::EditFreeze.label());
    assert!(
        app.project()
            .timeline
            .clip(id)
            .unwrap()
            .contains(app.shown_time())
    );
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), history);
}
