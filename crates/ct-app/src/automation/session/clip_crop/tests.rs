//! Raw saved values and existing ownership/read policy, never visual sampling.
use super::*;
use crate::{
    EditorApp,
    automation::{protocol::*, session::Session},
    document::Document,
    settings::Settings,
};
use ct_model::{ClipId, ClipSource, MediaId, Project, Time};
use egui::Context;
use serde_json::json;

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
            app.has_open_live_edit()
        ),
        ui
    );
    reply
}
fn page(reply: &Reply) -> &Inspection {
    let Outcome::Inspection(page) = reply.result.as_ref().unwrap() else {
        panic!()
    };
    page
}

#[test]
fn clip_crop_raw_required_wire_busy_read_retry_and_owner_reuse_are_inert() {
    let legacy = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
    let old: ClipInfo = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(old.crop, None);
    assert_eq!(serde_json::to_value(old).unwrap(), legacy);
    let wire = json!({"state":"constant","value":["-0","1.25","-0.125","3"]});
    let parsed: ClipCrop = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(&parsed).unwrap(), wire);
    let mut current = legacy;
    current["crop"] = wire;
    assert_eq!(
        serde_json::from_value::<ClipInfo>(current).unwrap().crop,
        Some(parsed)
    );
    for bad in [
        json!({"state":"constant"}),
        json!({"state":"constant","value":["0","0","0"]}),
        json!({"state":"constant","value":["0","0","0","0","0"]}),
        json!({"state":"constant","value":[0,"0","0","0"]}),
        json!({"state":"constant","value":["-0.0","0","0","0"]}),
        json!({"state":"constant","value":["NaN","0","0","0"]}),
        json!({"state":"constant","value":["1.0","0","0","0"]}),
        json!({"state":"custom","value":["0","0","0","0"]}),
        json!({"state":"invalid","keys":[]}),
    ] {
        assert!(serde_json::from_value::<ClipCrop>(bad).is_err());
    }
    for state in [ClipCrop::Custom {}, ClipCrop::Invalid {}] {
        assert_eq!(
            serde_json::from_value::<ClipCrop>(serde_json::to_value(&state).unwrap()).unwrap(),
            state
        );
    }

    let mut constant = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Color([10, 20, 30, 255]),
        Time::ZERO,
        None,
    );
    constant.id = ClipId(41);
    constant.transform.crop.value = [-0.0, 1.25, -0.125, 3.0];
    let ClipCrop::Constant { value } = inspect(&constant) else {
        panic!()
    };
    assert_eq!(
        value.each_ref().map(|value| value.as_str()),
        ["-0", "1.25", "-0.125", "3"]
    );
    assert_ne!(
        ClipPoseValue::from_saved(-0.0),
        ClipPoseValue::from_saved(0.0)
    );
    for raw in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut invalid = constant.clone();
        invalid.transform.crop.value[2] = raw;
        let bits = invalid.transform.crop.value.map(f32::to_bits);
        assert_eq!(inspect(&invalid), ClipCrop::Invalid {});
        assert_eq!(invalid.transform.crop.value.map(f32::to_bits), bits);
    }
    let mut audio = constant.clone();
    audio.id = ClipId(42);
    audio.source = ClipSource::Media {
        media: MediaId(777),
        video_stream: None,
        audio_stream: Some(7),
    };
    audio.transform.crop.value = [0.25, 0.0, 0.0, 0.0];
    assert!(
        matches!(inspect(&audio), ClipCrop::Constant { .. }),
        "raw read does not apply picture eligibility or resolve the missing media"
    );
    let mut custom = constant.clone();
    custom.id = ClipId(43);
    custom.transform.crop.value = [f32::INFINITY; 4];
    custom.transform.crop.set_at(Time::ZERO, [0.0; 4], true);
    custom.transform.crop.keyframes[0].time = Time(-1);
    custom.transform.crop.keyframes[0].value = [f32::INFINITY; 4];
    assert_eq!(
        inspect(&custom),
        ClipCrop::Custom {},
        "keys presence alone, without sampling/curve validation"
    );
    let mut invalid = constant.clone();
    invalid.id = ClipId(44);
    invalid.transform.crop.value = [f32::INFINITY, 0.0, 0.0, 0.0];
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let mut project = Project::default();
    project.timeline.tracks[0].clips = vec![constant, audio, custom, invalid];
    project.timeline.tracks[0].locked = true;
    app.doc = Document::new(project, None);
    app.state.selection = vec![ClipId(41)];
    app.state.playhead = Time::from_millis(600);
    app.state.timeline.range = Some((Time::from_millis(100), Time::from_millis(1200)));
    app.reopen_live_edit(None, "Crop read retains human typing");
    let mut session = Session::new(&app, "clip-crop-read-test".into()).unwrap();
    let first = read(&mut session, &mut app, &ctx, request(1));
    let before_ref = page(&first).document.clone();
    let rows = &page(&first).clips;
    assert_eq!(rows.len(), 4);
    assert_eq!(
        rows[0].crop,
        Some(inspect(&app.root_project().timeline.tracks[0].clips[0]))
    );
    assert!(matches!(rows[1].crop, Some(ClipCrop::Constant { .. })));
    assert_eq!(rows[2].crop, Some(ClipCrop::Custom {}));
    assert_eq!(rows[3].crop, Some(ClipCrop::Invalid {}));
    assert!(page(&first).busy);
    assert!(app.has_open_live_edit());
    app.doc
        .editor
        .apply_root_untracked(|p| p.timeline.tracks[0].clips[0].transform.crop.value[0] = 0.375);
    assert_eq!(
        read(&mut session, &mut app, &ctx, request(1)),
        first,
        "exact retry retains the old raw snapshot"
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
    let Some(ClipCrop::Constant { value }) = &page(&fresh).clips[0].crop else {
        panic!()
    };
    assert_eq!(
        value.each_ref().map(|value| value.as_str()),
        ["0.375", "1.25", "-0.125", "3"]
    );
    assert!(app.has_open_live_edit());
    app.finish_live_edit(); // Explicit fixture teardown, never a read action.
    let numbers = (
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
        numbers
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
