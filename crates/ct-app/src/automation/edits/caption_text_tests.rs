//! Literal text edits reuse the atomic batch and preserve caption/source metadata.
use super::*;
use crate::{
    automation::{protocol::*, session::Session},
    document::Document,
};
use ct_model::{
    Group, Project,
    captions::{CaptionFade, CaptionFormat, CaptionId, CaptionTrack, CaptionTypewriter},
};
use egui::Context;
use serde_json::json;

const VTT: &str = "\u{feff}WEBVTT\r\n\r\nNOTE retained import comment\r\nUnchanged note\r\n\r\nalpha\r\n00:00:00.100 --> 00:00:00.900 align:start line:90%\r\nOriginal caption\r\n\r\nbeta\r\n00:00:01.000 --> 00:00:01.800 align:end\r\nOther cue\r\n";
struct Fixture {
    directory: tempfile::TempDir,
    source: std::path::PathBuf,
    ctx: Context,
    app: EditorApp,
    first: ClipId,
    locked: ClipId,
    group: ClipId,
    caption: CaptionId,
}
impl Fixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("generated-caption-import.vtt");
        std::fs::write(&source, VTT.as_bytes()).unwrap();
        let ctx = Context::default();
        let mut project = Project::default();
        project.timeline = Timeline::with_tracks(3);
        for track in &mut project.timeline.tracks {
            track.magnetic = false;
        }
        project.timeline.captions = CaptionTrack::parse(VTT, CaptionFormat::WebVtt).unwrap();
        let caption = project.timeline.captions.cues[0].id;
        let cue = project.timeline.captions.cue_mut(caption).unwrap();
        cue.style.text.bold = true;
        cue.fade = Some(CaptionFade::preset(cue.end - cue.start));
        cue.typewriter = Some(CaptionTypewriter::preset(cue.end - cue.start));
        let clip = || {
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Color([20, 40, 60, 255]),
                Time::ZERO,
                None,
            )
        };
        let first = project.timeline.insert_clip(0, clip()).unwrap();
        let locked = project.timeline.insert_clip(1, clip()).unwrap();
        project.timeline.tracks[1].locked = true;
        let mut child = Timeline::with_tracks(1);
        child.captions = project.timeline.captions.clone();
        child.insert_clip(0, clip()).unwrap();
        let group = project
            .timeline
            .insert_clip(
                2,
                Clip::new(
                    Time::ZERO,
                    Time::from_millis(2000),
                    ClipSource::Group(Box::new(Group::new(child))),
                    Time::ZERO,
                    Some(Time::from_millis(2000)),
                ),
            )
            .unwrap();
        let mut app =
            EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
        app.doc = Document::new(project, None);
        app.state.selection = vec![first];
        app.state.playhead = Time::from_millis(500);
        app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(700)));
        app.state.timeline.captions.selected = Some(caption);
        Self {
            directory,
            source,
            ctx,
            app,
            first,
            locked,
            group,
            caption,
        }
    }
    fn source_unchanged(&self) {
        assert_eq!(std::fs::read(&self.source).unwrap(), VTT.as_bytes());
    }
}
#[derive(Debug, PartialEq)]
struct Snapshot {
    project: Project,
    revision: u64,
    undo: Option<u64>,
    redo: Option<u64>,
    dirty: bool,
    selected: Vec<ClipId>,
    cue: Option<CaptionId>,
    playhead: Time,
    range: Option<(Time, Time)>,
}
fn snapshot(app: &EditorApp) -> Snapshot {
    Snapshot {
        project: app.root_project().clone(),
        revision: app.doc.editor.revision(),
        undo: app.doc.editor.undo_id(),
        redo: app.doc.editor.redo_id(),
        dirty: app.doc.is_dirty(),
        selected: app.state.selection.clone(),
        cue: app.state.timeline.captions.selected,
        playhead: app.state.playhead,
        range: app.state.timeline.range,
    }
}
fn edit(caption: CaptionId, text: &str) -> Edit {
    Edit::UpdateCaptionText {
        caption: U64(caption.0),
        text: text.into(),
    }
}
fn request(sequence: u64, document: Option<DocumentRef>, operations: Vec<Edit>) -> Request {
    Request {
        version: API_VERSION,
        sequence: U64(sequence),
        document,
        command: Command::EditBatch { operations },
    }
}

#[test]
fn caption_text_dto_is_literal_bounded_and_cannot_edit_other_caption_fields() {
    let valid =
        json!({"edit":"update_caption_text","caption":"18446744073709551615","text":"<&\"界\n"});
    let parsed: Edit = serde_json::from_value(valid.clone()).unwrap();
    assert_eq!(serde_json::to_value(parsed).unwrap(), valid);
    for invalid in [
        json!({"edit":"update_caption_text","caption":1,"text":"x"}),
        json!({"edit":"update_caption_text","caption":"01","text":"x"}),
        json!({"edit":"update_caption_text","caption":"1","text":"x","start":"0"}),
        json!({"edit":"update_caption_text","caption":"1","text":"x","fade":null}),
        json!({"edit":"update_caption_text","caption":"1","text":null}),
    ] {
        assert!(serde_json::from_value::<Edit>(invalid).is_err());
    }
    for text in [
        "x".repeat(MAX_TEXT_BYTES + 1),
        "界".repeat(MAX_TEXT_BYTES / 3 + 1),
        "bad\0text".into(),
    ] {
        assert_eq!(
            request(1, None, vec![edit(CaptionId(1), &text)])
                .validate()
                .unwrap_err()
                .code,
            Code::InvalidRequest
        );
    }
    assert!(
        request(
            1,
            None,
            vec![edit(CaptionId(1), &"x".repeat(MAX_TEXT_BYTES))]
        )
        .validate()
        .is_ok()
    );
    assert!(
        request(1, None, vec![edit(CaptionId(1), "")])
            .validate()
            .is_ok()
    );
    assert_eq!(
        request(1, None, vec![edit(CaptionId(1), "x"); MAX_BATCH + 1])
            .validate()
            .unwrap_err()
            .code,
        Code::InvalidRequest
    );
    assert!(
        Capabilities::default()
            .batch_edits
            .iter()
            .any(|name| name == "update_caption_text")
    );
}

#[test]
fn mixed_caption_batches_roll_back_then_one_text_edit_preserves_metadata_undo_and_save() {
    let mut f = Fixture::new();
    let before = snapshot(&f.app);
    let old = f
        .app
        .project()
        .timeline
        .captions
        .cue(f.caption)
        .unwrap()
        .text
        .clone();
    let noop = apply(&mut f.app, &[edit(f.caption, &old)], "Same caption text").unwrap();
    assert!(!noop.changed);
    assert_eq!(snapshot(&f.app), before);
    assert_eq!(
        f.app
            .project()
            .timeline
            .captions
            .export(CaptionFormat::WebVtt),
        VTT
    );
    let locked = apply(
        &mut f.app,
        &[
            edit(f.caption, "must roll back"),
            Edit::RenameClip {
                clip: U64(f.locked.0),
                name: Some("locked".into()),
            },
        ],
        "Atomic failure",
    )
    .err()
    .unwrap();
    assert_eq!((locked.code, locked.operation), (Code::Locked, Some(1)));
    assert_eq!(snapshot(&f.app), before);
    let missing = apply(
        &mut f.app,
        &[
            edit(f.caption, "must also roll back"),
            Edit::RenameClip {
                clip: U64(f.first.0),
                name: Some("tentative".into()),
            },
            edit(CaptionId(u64::MAX), "absent"),
        ],
        "Later missing caption",
    )
    .err()
    .unwrap();
    assert_eq!((missing.code, missing.operation), (Code::NotFound, Some(2)));
    assert_eq!(snapshot(&f.app), before);
    let text = "Explicit literal <caption> & \"界\"\nSecond line";
    let mut expected = before.project.clone();
    expected.timeline.captions.cue_mut(f.caption).unwrap().text = text.into();
    let changed = apply(
        &mut f.app,
        &[edit(f.caption, text)],
        "One caption text edit",
    )
    .unwrap();
    assert!(changed.changed);
    assert_eq!(
        changed.operations,
        vec![EditResult::UpdateCaptionText {
            caption: U64(f.caption.0)
        }]
    );
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(f.app.state.selection, before.selected);
    assert_eq!(f.app.state.timeline.captions.selected, before.cue);
    assert_eq!(f.app.state.playhead, before.playhead);
    assert_eq!(f.app.state.timeline.range, before.range);
    assert!(f.app.doc.editor.undo());
    assert_eq!(f.app.root_project(), &before.project);
    assert_eq!(
        f.app
            .project()
            .timeline
            .captions
            .export(CaptionFormat::WebVtt),
        VTT
    );
    assert!(!f.app.doc.editor.can_undo());
    let undone = snapshot(&f.app);
    assert!(
        !apply(&mut f.app, &[edit(f.caption, &old)], "Same after Undo")
            .unwrap()
            .changed
    );
    assert_eq!(
        snapshot(&f.app),
        undone,
        "no-op retains Redo and import bytes"
    );
    assert!(f.app.doc.editor.redo());
    assert_eq!(f.app.root_project(), &expected);
    let saved = f.directory.path().join("edited-caption.ctproj");
    f.app.doc.save_as(&saved).unwrap();
    assert_eq!(Document::open(&saved).unwrap().root_project(), &expected);
    f.source_unchanged();
}

#[test]
fn focused_caption_id_is_local_and_stale_or_reused_owner_refuses_without_history() {
    let mut f = Fixture::new();
    let mut session = Session::new(&f.app, "caption-text-authority-token".into()).unwrap();
    let root_ref = session.document_ref(&f.app);
    assert!(f.app.doc.editor.focus(vec![f.group]));
    let before = snapshot(&f.app);
    assert_eq!(
        session
            .dispatch(
                &mut f.app,
                &f.ctx,
                request(1, Some(root_ref), vec![edit(f.caption, "stale root")])
            )
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    assert_eq!(snapshot(&f.app), before);
    let current = session.document_ref(&f.app);
    let changed = session.dispatch(
        &mut f.app,
        &f.ctx,
        request(2, Some(current), vec![edit(f.caption, "Local group only")]),
    );
    assert!(matches!(
        changed.result,
        Ok(Outcome::Edited { changed: true, .. })
    ));
    assert_eq!(
        f.app.root_project().timeline.captions,
        before.project.timeline.captions
    );
    assert_eq!(
        f.app
            .project()
            .timeline
            .captions
            .cue(f.caption)
            .unwrap()
            .text,
        "Local group only"
    );
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[2].locked = true);
    let current = session.document_ref(&f.app);
    let locked = snapshot(&f.app);
    assert_eq!(
        session
            .dispatch(
                &mut f.app,
                &f.ctx,
                request(3, Some(current), vec![edit(f.caption, "locked ancestor")])
            )
            .result
            .unwrap_err()
            .code,
        Code::Locked
    );
    assert_eq!(snapshot(&f.app), locked);
    f.app.doc.editor = f.app.doc.editor.clone();
    let current = session.document_ref(&f.app);
    assert_eq!(
        session
            .dispatch(
                &mut f.app,
                &f.ctx,
                request(4, Some(current), vec![edit(f.caption, "new owner")])
            )
            .result
            .unwrap_err()
            .code,
        Code::WrongDocument
    );
    assert_eq!(snapshot(&f.app), locked);
    f.source_unchanged();
}

#[path = "caption_text_tests/cue_tests.rs"]
mod cue_tests;

#[path = "caption_text_tests/timing_tests.rs"]
mod timing_tests;

#[path = "caption_text_tests/marker_update_tests.rs"]
mod marker_update_tests;

#[path = "caption_text_tests/fade_tests.rs"]
mod fade_tests;

#[path = "caption_text_tests/typewriter_tests.rs"]
mod typewriter_tests;

#[path = "caption_text_tests/color_tests.rs"]
mod color_tests;

#[path = "caption_text_tests/alignment_tests.rs"]
mod alignment_tests;
