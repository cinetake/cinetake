//! Actual Open keeps the current document and history when persisted clocks are invalid.
use super::*;
use serde_json::Value;
use std::path::Path;

const MIN: i64 = 705_600;

fn color() -> Clip {
    Clip::new(
        Time::ZERO,
        Time::from_millis(1000),
        ClipSource::Color([31, 63, 127, 255]),
        Time::ZERO,
        None,
    )
}

fn generated(pair: bool, valid: bool) -> Vec<u8> {
    let mut project = Project::default();
    project.timeline.insert_clip(0, color()).unwrap();
    if pair {
        let mut second = color();
        second.start = Time::from_millis(1000);
        project.timeline.insert_clip(0, second).unwrap();
    }
    let mut json = serde_json::to_value(project).unwrap();
    let clips = json["timeline"]["tracks"][0]["clips"]
        .as_array_mut()
        .unwrap();
    clips[0]["start"] = Value::from(if pair {
        i64::MAX - 2 * MIN
    } else {
        i64::MAX - MIN + i64::from(!valid)
    });
    clips[0]["duration"] = Value::from(if pair { 2 * MIN + 1 } else { MIN });
    if pair {
        clips[1]["start"] = Value::from(i64::MAX - MIN);
        clips[1]["duration"] = Value::from(MIN);
    }
    serde_json::to_vec(&json).unwrap()
}

struct Existing {
    id: ClipId,
    original: Project,
    current: Project,
    future: Project,
    current_bytes: Vec<u8>,
}

fn existing(app: &mut EditorApp, path: &Path) -> Existing {
    let mut original = Project::default();
    let id = original.timeline.insert_clip(0, color()).unwrap();
    app.load_document(Document::new(original.clone(), Some(path.to_owned())));
    app.edit("First existing edit", |project| {
        project.timeline.tracks[0].clips[0].name = Some("First existing name".into());
        Ok(())
    })
    .unwrap();
    let current = app.doc.root_project().clone();
    app.edit("Second existing edit", |project| {
        project.timeline.tracks[0].clips[0].name = Some("Second existing name".into());
        Ok(())
    })
    .unwrap();
    let future = app.doc.root_project().clone();
    assert!(app.doc.editor.undo());
    assert_eq!(app.doc.root_project(), &current);
    app.doc.editor.mark_saved();
    assert!(app.doc.editor.can_undo());
    assert!(app.doc.editor.can_redo());
    assert!(!app.doc.is_dirty());
    let bytes = current.to_json(None).unwrap().into_bytes();
    std::fs::write(path, &bytes).unwrap();
    app.state.selection = vec![id];
    app.state.playhead = Time::from_millis(123);
    Existing {
        id,
        original,
        current,
        future,
        current_bytes: bytes,
    }
}

fn rejects_without_replacing(pair: bool) {
    let owned = tempfile::tempdir().unwrap();
    let current_path = owned.path().join("current.ctproj");
    let target_path = owned.path().join("invalid.ctproj");
    let target_bytes = generated(pair, false);
    std::fs::write(&target_path, &target_bytes).unwrap();
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, tests::settings(), None, None);
    let Existing {
        id,
        original,
        current,
        future,
        current_bytes,
    } = existing(&mut app, &current_path);
    let instance = app.doc.instance_id();
    let revision = app.doc.editor.revision();
    let epoch = app.doc.editor.identity_epoch();
    let undo_id = app.doc.editor.undo_id();
    let redo_id = app.doc.editor.redo_id();
    let settings = app.settings.clone();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        app.request(Pending::Open(Some(target_path.clone())));
    }));
    assert_eq!(std::fs::read(&target_path).unwrap(), target_bytes);
    assert_eq!(std::fs::read(&current_path).unwrap(), current_bytes);
    result.expect("actual Open must report invalid persisted clocks without unwinding");
    assert_eq!(
        app.doc.instance_id(),
        instance,
        "failed Open must keep document ownership"
    );
    assert_eq!(app.doc.path.as_ref(), Some(&current_path));
    assert_eq!(app.doc.root_project(), &current);
    assert_eq!(app.doc.editor.path(), &[]);
    assert_eq!(app.doc.editor.revision(), revision);
    assert_eq!(app.doc.editor.identity_epoch(), epoch);
    assert_eq!(app.doc.editor.undo_id(), undo_id);
    assert_eq!(app.doc.editor.redo_id(), redo_id);
    assert_eq!(app.doc.editor.undo_label(), Some("First existing edit"));
    assert_eq!(app.doc.editor.redo_label(), Some("Second existing edit"));
    assert!(!app.doc.is_dirty());
    assert_eq!(app.state.selection, vec![id]);
    assert_eq!(app.state.playhead, Time::from_millis(123));
    assert!(
        app.state.pending.is_none(),
        "the clean document must reach Open immediately"
    );
    assert_eq!(app.settings, settings);
    let notice = app
        .state
        .notice
        .as_ref()
        .expect("controlled Open error notice");
    assert!(notice.is_error);
    assert!(!notice.text.is_empty());
    // Exercise both retained history entries, not only their labels or IDs.
    app.execute(&ctx, Action::Redo);
    assert_eq!(app.doc.root_project(), &future);
    app.execute(&ctx, Action::Undo);
    assert_eq!(app.doc.root_project(), &current);
    app.execute(&ctx, Action::Undo);
    assert_eq!(app.doc.root_project(), &original);
    app.execute(&ctx, Action::Redo);
    assert_eq!(app.doc.root_project(), &current);
    assert_eq!(std::fs::read(&target_path).unwrap(), target_bytes);
    assert_eq!(std::fs::read(&current_path).unwrap(), current_bytes);
}

#[test]
fn actual_open_rejects_overflowing_end_without_replacing_current_document() {
    if crate::isolated_ui_test::run() {
        return;
    }
    rejects_without_replacing(false);
}

#[test]
fn actual_open_rejects_transition_scan_overflow_without_replacing_current_document() {
    if crate::isolated_ui_test::run() {
        return;
    }
    rejects_without_replacing(true);
}

#[test]
fn actual_open_accepts_exact_max_end_without_rewriting_source() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let owned = tempfile::tempdir().unwrap();
    let path = owned.path().join("legal-max.ctproj");
    let bytes = generated(false, true);
    std::fs::write(&path, &bytes).unwrap();
    let expected = Project::from_json(std::str::from_utf8(&bytes).unwrap(), None).unwrap();
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, tests::settings(), None, None);
    let instance = app.doc.instance_id();
    app.request(Pending::Open(Some(path.clone())));
    assert_ne!(app.doc.instance_id(), instance);
    assert_eq!(app.doc.path.as_ref(), Some(&path));
    assert_eq!(app.doc.root_project(), &expected);
    let clip = &app.doc.root_project().timeline.tracks[0].clips[0];
    assert_eq!(clip.start, Time(i64::MAX - MIN));
    assert_eq!(clip.duration, Time(MIN));
    assert_eq!(clip.end(), Time(i64::MAX));
    assert!(!app.doc.editor.can_undo());
    assert!(!app.doc.is_dirty());
    assert_eq!(app.settings.recent_projects.first(), Some(&path));
    assert!(app.state.notice.is_none());
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
}
