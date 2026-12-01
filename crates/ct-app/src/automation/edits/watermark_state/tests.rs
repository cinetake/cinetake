use super::*;
use crate::{
    EditorApp,
    automation::{protocol::*, session::Session},
    document::Document,
    settings::Settings,
};
use ct_model::{Clip, ClipSource, Group, Time, Timeline, project::Anchor};
use egui::Context;

fn stored() -> Watermark {
    Watermark {
        enabled: false,
        path: std::path::PathBuf::from("metadata-only:\0watermark.bmp"),
        anchor: Anchor::BottomRight,
        size: f32::from_bits(0x7fc00023),
        opacity: -0.0,
        margin: f32::INFINITY,
    }
}
fn anchor(value: WatermarkAnchor) -> Edit {
    Edit::SetWatermarkAnchor {
        watermark_anchor: value,
    }
}
fn history(app: &EditorApp) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    )
}
fn dispatch(
    session: &mut Session,
    app: &mut EditorApp,
    ctx: &Context,
    sequence: u64,
    operations: Vec<Edit>,
) -> Reply {
    let request = Request {
        version: API_VERSION,
        sequence: U64(sequence),
        document: Some(session.document_ref(app)),
        command: Command::EditBatch { operations },
    };
    session.dispatch(app, ctx, request)
}

#[test]
fn watermark_state_preserves_literal_slot_bits_rechecks_root_locks_and_admits_before_noop() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(3);
    project.settings.watermark = Some(stored());
    let original = project.clone();
    for edit in [
        Edit::SetWatermarkEnabled { enabled: true },
        anchor(WatermarkAnchor::TopLeft),
        anchor(WatermarkAnchor::TopRight),
        anchor(WatermarkAnchor::BottomLeft),
        anchor(WatermarkAnchor::BottomRight),
        anchor(WatermarkAnchor::Center),
    ] {
        let mut actual = original.clone();
        apply(&mut actual, &edit).unwrap();
        let mut expected = original.clone();
        match edit {
            Edit::SetWatermarkEnabled { enabled } => {
                expected.settings.watermark.as_mut().unwrap().enabled = enabled
            }
            Edit::SetWatermarkAnchor { watermark_anchor } => {
                expected.settings.watermark.as_mut().unwrap().anchor = watermark_anchor.into()
            }
            _ => unreachable!(),
        }
        assert!(same(
            actual.settings.watermark.as_ref(),
            expected.settings.watermark.as_ref()
        ));
        assert_eq!(format!("{actual:?}"), format!("{expected:?}"));
    }
    for track in 0..3 {
        for edit in [
            Edit::SetWatermarkEnabled { enabled: false },
            anchor(WatermarkAnchor::BottomRight),
            Edit::ClearWatermark {},
        ] {
            let mut actual = original.clone();
            actual.timeline.tracks[track].locked = true;
            let before = format!("{actual:?}");
            assert_eq!(apply(&mut actual, &edit), Err(EditError::Locked));
            assert_eq!(format!("{actual:?}"), before);
        }
    }
    let mut actual = original.clone();
    apply(&mut actual, &Edit::ClearWatermark {}).unwrap();
    assert!(actual.settings.watermark.is_none());
    apply(&mut actual, &Edit::ClearWatermark {}).unwrap();
    assert_eq!(
        apply(&mut actual, &Edit::SetWatermarkEnabled { enabled: false }),
        Err(EditError::NotFound)
    );
    assert_eq!(
        apply(&mut actual, &anchor(WatermarkAnchor::Center)),
        Err(EditError::NotFound)
    );
    actual.timeline.tracks[2].locked = true;
    assert_eq!(
        apply(&mut actual, &Edit::ClearWatermark {}),
        Err(EditError::Locked)
    );
    let mut changed = stored();
    changed.size = f32::from_bits(0x7fc00029);
    assert!(!same(Some(&stored()), Some(&changed)));
    changed = stored();
    changed.opacity = 0.0;
    assert!(!same(Some(&stored()), Some(&changed)));
    assert!(!same(Some(&stored()), None));
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let first = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Color([20, 40, 60, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let mut child = Timeline::with_tracks(1);
    child
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Color([1, 2, 3, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let group = project
        .timeline
        .insert_clip(
            1,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_millis(2000)),
            ),
        )
        .unwrap();
    project.timeline.tracks[0].clips[0].audio.volume.value = f32::NAN;
    app.doc = Document::new(project, None);
    app.set_selection(vec![first]);
    let mut session = Session::new(&app, "watermark-state-owned-fixture".into()).unwrap();
    let before = format!("{:?}", app.root_project());
    let h = history(&app);
    let epoch = app.doc.editor.identity_epoch();
    let noops = vec![
        Edit::SetWatermarkEnabled { enabled: true },
        anchor(WatermarkAnchor::Center),
        Edit::SetWatermarkEnabled { enabled: false },
        anchor(WatermarkAnchor::BottomRight),
    ];
    assert!(matches!(
        dispatch(&mut session, &mut app, &ctx, 1, noops).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(format!("{:?}", app.root_project()), before);
    assert_eq!(history(&app), h);
    assert_eq!(app.doc.editor.identity_epoch(), epoch);
    let draft = crate::project_format::FormatDraft::from_project(app.root_project());
    app.state.project_format.draft = Some(draft);
    assert_eq!(
        super::super::apply(
            &mut app,
            &[Edit::SetWatermarkEnabled { enabled: false }],
            "watermark draft refusal"
        )
        .err()
        .unwrap()
        .code,
        Code::Busy
    );
    assert_eq!(app.state.project_format.draft, Some(draft));
    assert_eq!(history(&app), h);
    app.state.project_format.draft = None;
    assert!(app.doc.editor.focus(vec![group]));
    assert_eq!(
        dispatch(
            &mut session,
            &mut app,
            &ctx,
            2,
            vec![Edit::SetWatermarkEnabled { enabled: false }]
        )
        .result
        .unwrap_err()
        .code,
        Code::InvalidEdit
    );
    assert!(app.doc.editor.focus(vec![]));
    app.doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[2].locked = true);
    let h = history(&app);
    assert_eq!(
        dispatch(
            &mut session,
            &mut app,
            &ctx,
            3,
            vec![Edit::SetWatermarkEnabled { enabled: false }]
        )
        .result
        .unwrap_err()
        .code,
        Code::Locked
    );
    assert_eq!(history(&app), h);
}
