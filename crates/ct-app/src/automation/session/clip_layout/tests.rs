//! Strict role strings and raw locked/live recipe snapshots, without sources.
use super::*;
use crate::{
    EditorApp,
    automation::{protocol::*, session::Session},
    document::Document,
    settings::Settings,
};
use ct_model::{
    ClipId, ClipSource, Easing, MediaId, Project, Time,
    timed_layout::{Channels, Guard, Options, Preset, Recipe, Segment, Sequence},
};
use egui::Context;
use serde_json::json;

fn recipe(clip: &Clip, role: Role) -> Recipe {
    Recipe {
        role,
        local_start: Time::ZERO,
        sequence: Sequence {
            duration: clip.duration,
            segments: vec![Segment {
                start: Time::ZERO,
                preset: Preset::PictureInPicture,
                transition: Time::ZERO,
                easing: Easing::Hold,
            }],
            options: Options::default(),
        },
        baseline: Channels::capture(clip),
        expected: Channels::capture(clip),
        guard: Guard::capture(clip, [1920, 1080], [1280, 720]).unwrap(),
    }
}
fn picture(id: u64) -> Clip {
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Media {
            media: MediaId(777),
            video_stream: Some(5),
            audio_stream: None,
        },
        Time::ZERO,
        Some(Time::from_millis(5000)),
    );
    clip.id = ClipId(id);
    clip
}
fn request(sequence: u64) -> Request {
    Request {
        version: API_VERSION,
        sequence: U64(sequence),
        document: None,
        command: Command::Inspect {
            clip_offset: U64(0),
            marker_offset: U64(0),
            limit: 64,
        },
    }
}
fn read(session: &mut Session, app: &mut EditorApp, ctx: &Context, request: Request) -> Reply {
    let original = app.root_project().clone();
    let history = (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    );
    let ui = (
        app.state.selection.clone(),
        app.state.timeline.captions.selected,
        app.state.playhead,
        app.state.timeline.range,
        app.state.preview_time,
        app.doc.editor.path().to_vec(),
        app.has_open_live_edit(),
        app.automation.is_busy(),
    );
    let reply = session.dispatch(app, ctx, request);
    assert_eq!(app.root_project(), &original);
    assert_eq!(
        (
            app.doc.editor.revision(),
            app.doc.editor.undo_id(),
            app.doc.editor.redo_id(),
            app.doc.is_dirty()
        ),
        history
    );
    assert_eq!(
        (
            app.state.selection.clone(),
            app.state.timeline.captions.selected,
            app.state.playhead,
            app.state.timeline.range,
            app.state.preview_time,
            app.doc.editor.path().to_vec(),
            app.has_open_live_edit(),
            app.automation.is_busy()
        ),
        ui
    );
    reply
}
fn page(reply: &Reply) -> &Inspection {
    let Outcome::Inspection(page) = reply.result.as_ref().unwrap() else {
        panic!("bounded current clip rows")
    };
    page
}

#[test]
fn layout_raw_role_ticks_count_busy_retry_and_reused_owner_read_preserve_editor_state() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let legacy = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
    let old: ClipInfo = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(old.timed_layout, None);
    assert_eq!(serde_json::to_value(old).unwrap(), legacy);
    for (role, text) in [
        (LayoutRole::Screen, "screen"),
        (LayoutRole::Camera, "camera"),
    ] {
        assert_eq!(serde_json::to_value(role).unwrap(), json!(text));
        assert_eq!(
            serde_json::from_value::<LayoutRole>(json!(text)).unwrap(),
            role
        );
    }
    for bad in [
        json!({"screen":null}),
        json!({"camera":{}}),
        json!("Screen"),
        json!("CAMERA"),
        json!(null),
        json!(0),
    ] {
        assert!(serde_json::from_value::<LayoutRole>(bad).is_err());
    }
    let wire = json!({"state":"recipe","role":"camera","local_start":"-9223372036854775808","duration":"9223372036854775807","segment_count":"18446744073709551615"});
    let raw: ClipLayoutInfo = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(raw).unwrap(), wire);
    for key in ["role", "local_start", "duration", "segment_count"] {
        let mut bad = wire.clone();
        bad.as_object_mut().unwrap().remove(key);
        assert!(serde_json::from_value::<ClipLayoutInfo>(bad).is_err());
    }
    for bad in [
        json!({"state":"recipe","role":{"camera":null},"local_start":"0","duration":"0","segment_count":"0"}),
        json!({"state":"recipe","role":"screen","local_start":0,"duration":"0","segment_count":"0"}),
        json!({"state":"recipe","role":"screen","local_start":"0","duration":"0","segment_count":"01"}),
        json!({"state":"none","role":"screen"}),
        json!({"state":"unknown"}),
    ] {
        assert!(serde_json::from_value::<ClipLayoutInfo>(bad).is_err());
    }
    assert_eq!(
        serde_json::to_value(ClipLayoutInfo::None {}).unwrap(),
        json!({"state":"none"})
    );
    let empty = picture(41);
    assert_eq!(inspect(&empty), ClipLayoutInfo::None {});
    let mut screen = picture(42);
    screen.timed_layout = Some(recipe(&screen, Role::Screen));
    let recipe = screen.timed_layout.as_mut().unwrap();
    recipe.local_start = Time(i64::MIN);
    recipe.sequence.duration = Time(i64::MAX);
    let segment = recipe.sequence.segments[0].clone();
    recipe
        .sequence
        .segments
        .resize(ct_model::timed_layout::MAX_SEGMENTS + 1, segment);
    recipe.baseline.scale.set_at(Time::ZERO, -1.0, true);
    recipe.baseline.scale.keyframes[0].time = Time(-7);
    recipe.guard.natural_size = [0, 0];
    screen.source = ClipSource::Color([1, 2, 3, 255]);
    let expected_screen = ClipLayoutInfo::Recipe {
        role: LayoutRole::Screen,
        local_start: I64(i64::MIN),
        duration: I64(i64::MAX),
        segment_count: U64(129),
    };
    assert_eq!(
        inspect(&screen),
        expected_screen,
        "no validation, natural-size/source lookup, key scan or stale classification"
    );
    let mut camera = picture(43);
    camera.timed_layout = Some(recipe_for_camera(&camera));
    let expected_camera = ClipLayoutInfo::Recipe {
        role: LayoutRole::Camera,
        local_start: I64(7),
        duration: I64(-9),
        segment_count: U64(0),
    };
    assert_eq!(inspect(&camera), expected_camera);
    let mut project = Project::default();
    project.timeline.tracks[0].clips = vec![empty, screen, camera];
    project.timeline.tracks[0].locked = true;
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    app.doc = Document::new(project, None);
    app.state.selection = vec![ClipId(42)];
    app.state.playhead = Time::from_millis(600);
    app.state.timeline.range = Some((Time::from_millis(100), Time::from_millis(1200)));
    app.reopen_live_edit(None, "Layout read retains human typing");
    let mut session = Session::new(&app, "clip-layout-read-fixture".into()).unwrap();
    let first = read(&mut session, &mut app, &ctx, request(1));
    assert!(page(&first).busy);
    assert!(page(&first).clips.iter().all(|row| row.locked));
    assert_eq!(
        page(&first)
            .clips
            .iter()
            .map(|row| row.timed_layout)
            .collect::<Vec<_>>(),
        vec![
            Some(ClipLayoutInfo::None {}),
            Some(expected_screen),
            Some(expected_camera)
        ]
    );
    let before_ref = page(&first).document.clone();
    app.doc.editor.apply_root_untracked(|project| {
        project.timeline.tracks[0].clips[1]
            .timed_layout
            .as_mut()
            .unwrap()
            .local_start = Time(19)
    });
    assert_eq!(
        read(&mut session, &mut app, &ctx, request(1)),
        first,
        "exact retry retains its prior raw snapshot"
    );
    let mut stale = request(2);
    stale.document = Some(before_ref);
    assert_eq!(
        read(&mut session, &mut app, &ctx, stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let fresh = read(&mut session, &mut app, &ctx, request(3));
    assert_eq!(
        page(&fresh).clips[1].timed_layout,
        Some(ClipLayoutInfo::Recipe {
            role: LayoutRole::Screen,
            local_start: I64(19),
            duration: I64(i64::MAX),
            segment_count: U64(129)
        })
    );
    assert!(app.has_open_live_edit());
    app.finish_live_edit(); // Explicit fixture teardown, never a read action.
    let counters = (
        app.doc.editor.identity_epoch(),
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
    );
    let replacement = app.doc.editor.clone();
    app.doc.editor = replacement;
    assert_eq!(
        (
            app.doc.editor.identity_epoch(),
            app.doc.editor.revision(),
            app.doc.editor.undo_id(),
            app.doc.editor.redo_id()
        ),
        counters
    );
    assert_eq!(
        read(&mut session, &mut app, &ctx, request(4))
            .result
            .unwrap_err()
            .code,
        Code::WrongDocument
    );
    assert_eq!(
        read(&mut session, &mut app, &ctx, request(5))
            .result
            .unwrap_err()
            .code,
        Code::Revoked
    );
}

fn recipe_for_camera(clip: &Clip) -> Recipe {
    let mut recipe = recipe(clip, Role::Camera);
    recipe.local_start = Time(7);
    recipe.sequence.duration = Time(-9);
    recipe.sequence.segments.clear();
    recipe
}
