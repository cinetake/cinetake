//! Generated legal endpoints through real UI keyboard and transport buttons.
//! No playback device, imported media, native window or OS input.
use super::*;
use ct_model::{Clip, ClipId, ClipSource, FrameRate, Project, Time};

const MIN: i64 = 705_600;
const FRAME_30: i64 = 23_520_000;

fn bytes(end: Time) -> Vec<u8> {
    let mut project = Project::default();
    project.settings.canvas = [640, 360];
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
    project.timeline.tracks[0].locked = true;
    let mut value = serde_json::to_value(project).unwrap();
    let clip = &mut value["timeline"]["tracks"][0]["clips"][0];
    clip["start"] = (end.ticks() - MIN).into();
    clip["duration"] = MIN.into();
    serde_json::to_vec(&value).unwrap()
}

struct Retained {
    project: Project,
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

impl Retained {
    fn assert_same(&self, a: &EditorApp) {
        assert_eq!(a.root_project(), &self.project);
        assert_eq!(a.doc.instance_id(), self.instance);
        assert_eq!(a.doc.editor.revision(), self.revision);
        assert_eq!(a.doc.editor.identity_epoch(), self.epoch);
        assert_eq!(a.doc.editor.undo_id(), self.undo);
        assert_eq!(a.doc.editor.redo_id(), self.redo);
        assert_eq!(
            a.doc.editor.undo_label(),
            Some("Terminal first settings edit")
        );
        assert_eq!(
            a.doc.editor.redo_label(),
            Some("Terminal future settings edit")
        );
        assert!(a.doc.is_dirty());
        assert!(a.doc.editor.path().is_empty());
        assert_eq!(a.state.selection, self.selection);
        assert_eq!(a.state.timeline.range, self.range);
        assert_eq!(a.settings, self.settings);
        assert!(a.project().timeline.tracks[0].locked);
    }
}

fn click_transport(h: &mut Harness<'static, Option<EditorApp>>, action: Action) {
    let shortcut = app(h).settings.shortcuts.primary(action).unwrap();
    let label = format!("{} ({})", action.label(), h.ctx.format_shortcut(&shortcut));
    let button = h.get_by_role_and_label(egui::accesskit::Role::Button, &label);
    assert!(
        !button.accesskit_node().is_disabled(),
        "transport stays enabled on a locked track"
    );
    button.click();
    h.run_idle();
}

fn assert_position(h: &mut Harness<'static, Option<EditorApp>>, expected: Time) {
    let a = app(h);
    assert_eq!(a.state.playhead, expected, "accepted transport position");
    assert_eq!(
        a.player.position(),
        expected,
        "actual paused player sync after UI frames"
    );
    assert!(!a.player.is_playing());
    assert!(
        a.preview.is_none(),
        "this witness owns timeline transport, not media preview"
    );
}

pub fn flow(end: Time, first: Time, second: Time, suffix: &str) {
    let owned = tempfile::tempdir().unwrap();
    let path = owned.path().join("legal-terminal-navigation.ctproj");
    let original = bytes(end);
    std::fs::write(&path, &original).unwrap();
    let loaded = ct_app::document::Document::open(&path).unwrap();
    assert_eq!(loaded.root_project().timeline.end(), end);
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    app(&mut h).doc = loaded;
    app(&mut h).state.playhead = Time::ZERO;
    app(&mut h)
        .edit("Terminal first settings edit", |p| {
            p.settings.background = [20, 30, 40, 255];
            Ok(())
        })
        .unwrap();
    let current = app(&mut h).root_project().clone();
    app(&mut h)
        .edit("Terminal future settings edit", |p| {
            p.settings.background = [40, 30, 20, 255];
            Ok(())
        })
        .unwrap();
    let future = app(&mut h).root_project().clone();
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &current);
    let id = app(&mut h).project().timeline.tracks[0].clips[0].id;
    app(&mut h).state.selection = vec![id];
    app(&mut h).state.timeline.range = Some((Time::ZERO, Time(MIN)));
    h.run_idle();
    assert_position(&mut h, Time::ZERO);
    let before = {
        let a = app(&mut h);
        Retained {
            project: current,
            future,
            instance: a.doc.instance_id(),
            revision: a.doc.editor.revision(),
            epoch: a.doc.editor.identity_epoch(),
            undo: a.doc.editor.undo_id(),
            redo: a.doc.editor.redo_id(),
            selection: a.state.selection.clone(),
            range: a.state.timeline.range,
            settings: a.settings.clone(),
        }
    };
    assert!(app(&mut h).is_enabled(Action::NextFrame));
    h.key_press(Key::End);
    h.run_idle();
    assert_position(&mut h, end);
    h.key_press(Key::ArrowRight);
    h.run_idle();
    assert_position(&mut h, first);
    click_transport(&mut h, Action::NextFrame);
    assert_position(&mut h, second);
    before.assert_same(app(&mut h));
    assert_eq!(app(&mut h).doc.path.as_ref(), Some(&path));
    assert_eq!(std::fs::read(&path).unwrap(), original);
    screenshot(&mut h, &format!("phase13-terminal-navigation-{suffix}"));
    click_transport(&mut h, Action::PrevFrame);
    assert_position(&mut h, Time(second.ticks() - FRAME_30));
    h.key_press(Key::Home);
    h.run_idle();
    assert_position(&mut h, Time::ZERO);
    h.key_press(Key::ArrowLeft);
    h.run_idle();
    assert_position(&mut h, Time::ZERO);
    before.assert_same(app(&mut h));
    h.key_press_modifiers(Modifiers::COMMAND, Key::Y);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before.future);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before.project);
    assert_eq!(std::fs::read(&path).unwrap(), original);
}
