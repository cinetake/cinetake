use super::*;
use crate::{
    EditorApp,
    automation::{protocol::*, session::Session},
    document::Document,
    settings::Settings,
};
use ct_model::{
    Animatable, ClipSource, Group, Project,
    annotation::{Annotation, ShapeKind},
    behavior::{BehaviorKind, BehaviorPhase},
};
use egui::Context;

fn picture() -> Clip {
    Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Color([20, 40, 60, 255]),
        Time::ZERO,
        None,
    )
}
fn add_op(id: ClipId) -> Edit {
    Edit::AddClipBehavior {
        clip: U64(id.0),
        behavior_kind: ClipBehaviorKind::Slide,
        behavior_phase: ClipBehaviorPhase::Exit,
    }
}
fn remove_op(id: ClipId, index: u64) -> Edit {
    Edit::RemoveClipBehavior {
        clip: U64(id.0),
        index: U64(index),
    }
}

#[test]
fn behavior_presets_use_exact_model_defaults_and_index_removal_preserves_other_content_and_repairs_legacy()
 {
    let mut original = Timeline::with_tracks(2);
    let mut clip = picture();
    let mut saved = Behavior::new(BehaviorKind::Fade, BehaviorPhase::Entry, clip.duration);
    saved.amount = -0.0;
    saved.cycles = 7.25;
    saved.progress.value = -0.0;
    saved.progress.set_at(Time(17), 0.125, true);
    clip.transform.behaviors = vec![saved.clone(), saved];
    clip.transform.behaviors[1].amount = 0.75;
    clip.source_in = Time(7);
    clip.transform.position.set_at(Time(13), [17.0, 23.0], true);
    clip.transform.rotation.set_at(Time(19), 12.5, true);
    clip.audio.volume.set_at(Time(31), 0.25, true);
    let id = original.insert_clip(0, clip).unwrap();
    let partner = original.insert_clip(1, picture()).unwrap();
    original.link_clips(&[id, partner]).unwrap();
    for kind in BehaviorKind::ALL {
        for phase in BehaviorPhase::ALL {
            for duration in [
                Time(1),
                Time::from_millis(100),
                Time::from_millis(2000),
                Time(i64::MAX),
            ] {
                let mut actual = original.clone();
                actual.tracks[0].clips[0].duration = duration;
                let mut expected = actual.clone();
                expected.tracks[0].clips[0]
                    .transform
                    .behaviors
                    .push(Behavior::new(kind, phase, duration));
                assert_eq!(
                    add(&mut actual, id, kind.into(), phase.into()).unwrap(),
                    U64(2)
                );
                assert_eq!(
                    actual, expected,
                    "ordinary model preset for {kind:?}/{phase:?}/{duration:?}"
                );
            }
        }
    }
    let mut actual = original.clone();
    remove(&mut actual, id, U64(0)).unwrap();
    let mut expected = original.clone();
    expected.tracks[0].clips[0].transform.behaviors.remove(0);
    assert_eq!(
        actual, expected,
        "duplicate kind/phase removes the exact requested row only"
    );
    assert_eq!(
        actual.tracks[0].clips[0].transform.behaviors[0].amount,
        0.75
    );
    for reason in 0..5 {
        let mut actual = original.clone();
        match reason {
            0 => actual.tracks[0].locked = true,
            1 => {
                let copy = actual.tracks[0].clips[0].clone();
                actual.tracks[1].clips.push(copy);
            }
            2 => actual.tracks[0].clips[0].duration = Time::ZERO,
            3 => actual.tracks[0].clips[0].duration = Time(-1),
            4 => {
                actual.tracks[0].clips[0].source = ClipSource::Media {
                    media: ct_model::MediaId(777),
                    video_stream: None,
                    audio_stream: Some(0),
                }
            }
            _ => unreachable!(),
        }
        let before = actual.clone();
        assert!(
            add(
                &mut actual,
                id,
                ClipBehaviorKind::Fade,
                ClipBehaviorPhase::Entry
            )
            .is_err()
        );
        assert!(remove(&mut actual, id, U64(0)).is_err());
        assert_eq!(actual, before);
    }
    let mut actual = original.clone();
    actual.tracks[0].clips[0].source =
        ClipSource::Annotation(Box::new(Annotation::shape(ShapeKind::Rectangle, [255; 4])));
    assert!(
        add(
            &mut actual,
            id,
            ClipBehaviorKind::Typewriter,
            ClipBehaviorPhase::Entry
        )
        .is_ok(),
        "UI has_video annotation eligibility remains"
    );
    let mut actual = original.clone();
    for missing in [ClipId(0), ClipId(u64::MAX)] {
        assert_eq!(
            remove(&mut actual, missing, U64(0)),
            Err(EditError::NotFound)
        );
    }
    for index in [2, u64::MAX] {
        assert_eq!(
            remove(&mut actual, id, U64(index)),
            Err(EditError::NotFound)
        );
    }
    assert_eq!(actual, original);
    let preset = Behavior::new(
        BehaviorKind::Shake,
        BehaviorPhase::During,
        Time::from_millis(2000),
    );
    actual.tracks[0].clips[0].transform.behaviors = vec![preset; 33];
    assert!(
        add(
            &mut actual,
            id,
            ClipBehaviorKind::Fade,
            ClipBehaviorPhase::Entry
        )
        .is_err()
    );
    actual.tracks[0].clips[0].transform.behaviors[32].amount = f32::NAN;
    actual.tracks[0].clips[0].transform.behaviors[32].cycles = f32::INFINITY;
    actual.tracks[0].clips[0].transform.behaviors[32].progress = Animatable::constant(f32::NAN);
    remove(&mut actual, id, U64(32)).unwrap();
    assert_eq!(actual.tracks[0].clips[0].transform.behaviors.len(), 32);
    assert!(
        add(
            &mut actual,
            id,
            ClipBehaviorKind::Fade,
            ClipBehaviorPhase::Entry
        )
        .is_err()
    );
    remove(&mut actual, id, U64(31)).unwrap();
    assert_eq!(
        add(
            &mut actual,
            id,
            ClipBehaviorKind::Fade,
            ClipBehaviorPhase::Entry
        )
        .unwrap(),
        U64(31)
    );
    let mut bits = original.clone();
    bits.tracks[0].clips[0].transform.behaviors[0]
        .progress
        .value = 0.0;
    assert!(!same(&original, &bits));
    let mut bits = original.clone();
    bits.tracks[0].clips[0].transform.behaviors[0].amount = 0.0;
    assert!(!same(&original, &bits));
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
    let req = Request {
        version: API_VERSION,
        sequence: U64(sequence),
        document: Some(session.document_ref(app)),
        command: Command::EditBatch { operations },
    };
    session.dispatch(app, ctx, req)
}
#[test]
fn behavior_actor_net_noop_keeps_nan_history_and_checks_busy_owner_ancestor_fixedpoint_before_equality()
 {
    if crate::isolated_ui_test::run() {
        return;
    }
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let mut child = Timeline::with_tracks(1);
    let mut clip = picture();
    let mut saved = Behavior::new(BehaviorKind::Fade, BehaviorPhase::Entry, clip.duration);
    saved.amount = f32::from_bits(0x7fc00017);
    saved.progress.value = -0.0;
    clip.transform.behaviors.push(saved);
    clip.audio.volume.value = f32::NAN;
    let id = child.insert_clip(0, clip).unwrap();
    let mut wrapper = picture();
    wrapper.source_len = Some(wrapper.duration);
    wrapper.source = ClipSource::Group(Box::new(Group::new(child)));
    let mut project = Project::default();
    let group = project.timeline.insert_clip(0, wrapper).unwrap();
    app.doc = Document::new(project, None);
    crate::ui::groups::open(&mut app, group);
    let mut session = Session::new(&app, "owned-behavior-presets-fixture".into()).unwrap();
    let noop = || vec![add_op(id), remove_op(id, 1)];
    let before = format!("{:?}", app.root_project());
    let h = history(&app);
    let epoch = app.doc.editor.identity_epoch();
    assert!(matches!(
        dispatch(&mut session, &mut app, &ctx, 1, noop()).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(format!("{:?}", app.root_project()), before);
    assert_eq!(history(&app), h);
    assert_eq!(app.doc.editor.identity_epoch(), epoch);
    app.state.pending = Some(crate::app::Pending::Quit);
    assert_eq!(
        dispatch(&mut session, &mut app, &ctx, 2, noop())
            .result
            .unwrap_err()
            .code,
        Code::Busy
    );
    app.state.pending = None;
    app.reopen_live_edit(None, "human behavior edit");
    assert_eq!(
        dispatch(&mut session, &mut app, &ctx, 3, noop())
            .result
            .unwrap_err()
            .code,
        Code::Busy
    );
    app.finish_live_edit();
    app.doc.editor.apply_root_untracked(|p| {
        let at = p.timeline.find(group).unwrap();
        let wrapper = &mut p.timeline.tracks[at.track].clips[at.index];
        wrapper.duration = Time::from_millis(3000);
        wrapper.source_len = Some(wrapper.duration);
    });
    let before = format!("{:?}", app.root_project());
    let h = history(&app);
    assert_eq!(
        dispatch(&mut session, &mut app, &ctx, 4, noop())
            .result
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
    assert_eq!(format!("{:?}", app.root_project()), before);
    assert_eq!(history(&app), h);
    app.doc.editor.apply_root_untracked(|p| {
        let at = p.timeline.find(group).unwrap();
        p.timeline.tracks[at.track].locked = true;
    });
    assert_eq!(
        dispatch(&mut session, &mut app, &ctx, 5, noop())
            .result
            .unwrap_err()
            .code,
        Code::Locked
    );
    let replacement = app.doc.editor.clone();
    let previous = std::mem::replace(&mut app.doc.editor, replacement);
    assert!(!session.observe(&app));
    app.doc.editor = previous;
    assert_eq!(
        dispatch(&mut session, &mut app, &ctx, 6, noop())
            .result
            .unwrap_err()
            .code,
        Code::Revoked
    );
}
