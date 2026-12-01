//! Actual registered transport commands on a legal loaded extreme timeline.
//! Generated Color-only metadata; no device, media decode or physical UI input.
use super::*;

const MIN: i64 = 705_600;
const FRAME_30: i64 = 23_520_000;

fn generated(end: Time) -> Vec<u8> {
    let mut project = Project::default();
    project.settings.frame_rate = FrameRate::FPS_30;
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(1000),
                ClipSource::Color([31, 63, 127, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let mut json = serde_json::to_value(project).unwrap();
    let clip = &mut json["timeline"]["tracks"][0]["clips"][0];
    clip["start"] = (end.ticks() - MIN).into();
    clip["duration"] = MIN.into();
    serde_json::to_vec(&json).unwrap()
}

struct History {
    original: Project,
    current: Project,
    future: Project,
    instance: u64,
    revision: u64,
    epoch: u64,
    undo: Option<u64>,
    redo: Option<u64>,
    selection: Vec<ClipId>,
    range: Option<(Time, Time)>,
    settings: Settings,
}

impl History {
    fn prepare(app: &mut EditorApp, ctx: &Context) -> Self {
        let original = app.doc.root_project().clone();
        let id = original.timeline.tracks[0].clips[0].id;
        app.edit("Navigation first edit", |project| {
            project.timeline.tracks[0].clips[0].name = Some("Current synthetic clip".into());
            Ok(())
        })
        .unwrap();
        let current = app.doc.root_project().clone();
        app.edit("Navigation future edit", |project| {
            project.timeline.tracks[0].clips[0].name = Some("Future synthetic clip".into());
            Ok(())
        })
        .unwrap();
        let future = app.doc.root_project().clone();
        app.execute(ctx, Action::Undo);
        assert_eq!(app.doc.root_project(), &current);
        assert!(app.doc.editor.can_undo());
        assert!(app.doc.editor.can_redo());
        assert!(app.doc.is_dirty());
        app.state.selection = vec![id];
        app.state.timeline.range = Some((Time::ZERO, Time(MIN)));
        Self {
            original,
            current,
            future,
            instance: app.doc.instance_id(),
            revision: app.doc.editor.revision(),
            epoch: app.doc.editor.identity_epoch(),
            undo: app.doc.editor.undo_id(),
            redo: app.doc.editor.redo_id(),
            selection: app.state.selection.clone(),
            range: app.state.timeline.range,
            settings: app.settings.clone(),
        }
    }

    fn assert_retained(&self, app: &EditorApp) {
        assert_eq!(app.doc.root_project(), &self.current);
        assert_eq!(app.doc.instance_id(), self.instance);
        assert_eq!(app.doc.editor.revision(), self.revision);
        assert_eq!(app.doc.editor.identity_epoch(), self.epoch);
        assert_eq!(app.doc.editor.undo_id(), self.undo);
        assert_eq!(app.doc.editor.redo_id(), self.redo);
        assert_eq!(app.doc.editor.undo_label(), Some("Navigation first edit"));
        assert_eq!(app.doc.editor.redo_label(), Some("Navigation future edit"));
        assert!(app.doc.is_dirty());
        assert_eq!(app.doc.editor.path(), &[]);
        assert_eq!(app.state.selection, self.selection);
        assert_eq!(app.state.timeline.range, self.range);
        assert_eq!(app.settings, self.settings);
    }

    fn exercise(&self, app: &mut EditorApp, ctx: &Context) {
        app.execute(ctx, Action::Redo);
        assert_eq!(app.doc.root_project(), &self.future);
        app.execute(ctx, Action::Undo);
        assert_eq!(app.doc.root_project(), &self.current);
        app.execute(ctx, Action::Undo);
        assert_eq!(app.doc.root_project(), &self.original);
        app.execute(ctx, Action::Redo);
        assert_eq!(app.doc.root_project(), &self.current);
    }
}

fn actual_open_then_step(end: Time, expected_first: Time, expected_second: Time) {
    let owned = tempfile::tempdir().unwrap();
    let path = owned.path().join("generated-legal-navigation.ctproj");
    let bytes = generated(end);
    std::fs::write(&path, &bytes).unwrap();
    let expected = Project::from_json(std::str::from_utf8(&bytes).unwrap(), None)
        .expect("the generated timeline must be legal before any app command");
    assert_eq!(expected.timeline.end(), end);
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, tests::settings(), None, None);
    let old_instance = app.doc.instance_id();
    app.request(Pending::Open(Some(path.clone())));
    assert_ne!(app.doc.instance_id(), old_instance);
    assert_eq!(app.doc.path.as_ref(), Some(&path));
    assert_eq!(app.doc.root_project(), &expected);
    assert!(app.state.pending.is_none());
    assert!(app.state.notice.is_none());
    let history = History::prepare(&mut app, &ctx);
    assert_eq!(app.frame_rate().frame_duration(), Time(FRAME_30));
    assert!(app.is_enabled(Action::GotoEnd));
    assert!(app.is_enabled(Action::NextFrame));
    app.execute(&ctx, Action::GotoEnd);
    assert_eq!(
        app.state.playhead, end,
        "actual GotoEnd reaches the loaded endpoint"
    );
    let first = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        app.execute(&ctx, Action::NextFrame);
    }));
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    first.expect("actual NextFrame must remain controlled at the representable time boundary");
    assert_eq!(
        app.state.playhead, expected_first,
        "first step must keep its exact bounded value"
    );
    assert!(
        app.state.playhead >= end,
        "NextFrame must never wrap or move backwards"
    );
    app.execute(&ctx, Action::NextFrame);
    assert_eq!(app.state.playhead, expected_second);
    app.execute(&ctx, Action::PrevFrame);
    assert_eq!(app.state.playhead, Time(expected_second.ticks() - FRAME_30));
    app.execute(&ctx, Action::GotoStart);
    assert_eq!(app.state.playhead, Time::ZERO);
    app.execute(&ctx, Action::PrevFrame);
    assert_eq!(app.state.playhead, Time::ZERO);
    history.assert_retained(&app);
    assert_eq!(app.doc.path.as_ref(), Some(&path));
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    history.exercise(&mut app, &ctx);
    assert_eq!(app.doc.path.as_ref(), Some(&path));
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
}

#[test]
fn actual_open_goto_end_next_frame_stays_at_exact_max_without_editing() {
    if crate::isolated_ui_test::run() {
        return;
    }
    actual_open_then_step(Time(i64::MAX), Time(i64::MAX), Time(i64::MAX));
}

#[test]
fn actual_open_goto_end_next_frame_caps_only_the_representable_domain() {
    if crate::isolated_ui_test::run() {
        return;
    }
    actual_open_then_step(
        Time(i64::MAX - FRAME_30 / 2),
        Time(i64::MAX),
        Time(i64::MAX),
    );
}

#[test]
fn actual_open_ordinary_frame_steps_still_pass_content_end_and_keep_history() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let end = Time::from_millis(2000);
    actual_open_then_step(
        end,
        Time(end.ticks() + FRAME_30),
        Time(end.ticks() + 2 * FRAME_30),
    );
}

#[test]
fn custom_rate_frame_steps_land_on_each_rounded_boundary_in_both_directions() {
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, tests::settings(), None, None);
    let mut project = Project::default();
    let rate = FrameRate::new(29, 1);
    project.settings.frame_rate = rate;
    app.load_document(Document::new(project, None));
    for frame in 1..=29 {
        app.execute(&ctx, Action::NextFrame);
        assert_eq!(app.state.playhead, rate.time_of_frame(frame));
    }
    for frame in (0..29).rev() {
        app.execute(&ctx, Action::PrevFrame);
        assert_eq!(app.state.playhead, rate.time_of_frame(frame));
    }
    assert!(!app.doc.is_dirty());
}

#[test]
fn successful_ripple_delete_seeks_the_running_player_to_the_cut() {
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, tests::settings(), None, None);
    let mut project = Project::default();
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(20.0),
                ClipSource::Color([255; 4]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    app.load_document(Document::new(project, None));
    app.sync_player();
    app.seek_timeline(Time::from_seconds(10.0));
    app.player.play();
    let start = Time::from_seconds(2.0);
    app.state.timeline.range = Some((start, Time::from_seconds(3.0)));
    app.execute(&ctx, Action::RippleDelete);
    app.sync_player();
    assert_eq!(app.project().timeline.end(), Time::from_seconds(19.0));
    assert!(app.state.timeline.range.is_none());
    assert_eq!(app.state.playhead, start);
    assert!(app.player.is_playing());
    let position = app.player.position();
    assert!(
        position >= start && position < Time::from_seconds(3.0),
        "{position:?}"
    );
}

#[test]
fn transport_moves_the_live_playback_clock() {
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, tests::settings(), None, None);
    let end = Time::from_seconds(20.0);
    let project = Project::from_json(std::str::from_utf8(&generated(end)).unwrap(), None).unwrap();
    app.load_document(Document::new(project, None));
    let frame = app.frame_rate().frame_duration();
    let origin = Time::from_seconds(10.0);
    for (action, expected) in [
        (Action::GotoStart, Time::ZERO),
        (Action::PrevFrame, origin - frame),
        (Action::NextFrame, origin + frame),
        (Action::GotoEnd, end),
    ] {
        app.state.playhead = origin;
        app.player.seek(origin);
        app.player.play();
        assert!(app.player.is_playing());
        app.execute(&ctx, action);
        app.sync_player();
        app.player.update();
        assert_eq!(app.state.playhead, expected);
        let actual = app.player.position();
        assert!(
            actual >= expected && actual < expected + frame,
            "{action:?}: {actual:?}"
        );
        app.player.pause();
    }
}
