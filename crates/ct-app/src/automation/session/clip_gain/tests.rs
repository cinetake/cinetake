//! Raw volume, strict bounded DTO and unchanged read/ownership semantics only.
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
fn page(reply: &Reply) -> &Inspection {
    let Outcome::Inspection(page) = reply.result.as_ref().unwrap() else {
        panic!()
    };
    page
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

#[test]
fn clip_audio_gain_raw_serialization_busy_retry_and_reused_owner_reads_are_inert() {
    let legacy = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
    let old: ClipInfo = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(old.audio_gain, None);
    assert_eq!(serde_json::to_value(old).unwrap(), legacy);
    for value in [0.0_f32, -0.0, -1.25, 0.5, 4.5, f32::MAX, f32::from_bits(1)] {
        let wire = json!({"state":"constant","linear_gain":value.to_string()});
        let gain: ClipAudioGain = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(&gain).unwrap(), wire);
        let mut current = legacy.clone();
        current["audio_gain"] = wire;
        assert_eq!(
            serde_json::from_value::<ClipInfo>(current)
                .unwrap()
                .audio_gain,
            Some(gain)
        );
    }
    for bad in [
        json!({"state":"constant"}),
        json!({"state":"constant","linear_gain":0.5}),
        json!({"state":"constant","linear_gain":"1.0"}),
        json!({"state":"constant","linear_gain":"-0.0"}),
        json!({"state":"constant","linear_gain":"NaN"}),
        json!({"state":"constant","linear_gain":"inf"}),
        json!({"state":"constant","linear_gain":"0".repeat(65)}),
        json!({"state":"custom","linear_gain":"1"}),
        json!({"state":"invalid","value":"1"}),
    ] {
        assert!(serde_json::from_value::<ClipAudioGain>(bad).is_err());
    }
    for value in [ClipAudioGain::Custom {}, ClipAudioGain::Invalid {}] {
        assert_eq!(
            serde_json::from_value::<ClipAudioGain>(serde_json::to_value(&value).unwrap()).unwrap(),
            value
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
    constant.audio.volume.value = -0.0;
    let ClipAudioGain::Constant { linear_gain } = inspect(&constant) else {
        panic!()
    };
    assert_eq!(linear_gain.as_str(), "-0");
    assert_ne!(TrackGain::from_saved(-0.0), TrackGain::from_saved(0.0));
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut invalid = constant.clone();
        invalid.audio.volume.value = value;
        let before = value.to_bits();
        assert_eq!(inspect(&invalid), ClipAudioGain::Invalid {});
        assert_eq!(invalid.audio.volume.value.to_bits(), before);
    }
    let mut audio = constant.clone();
    audio.id = ClipId(42);
    audio.source = ClipSource::Media {
        media: MediaId(777),
        video_stream: None,
        audio_stream: Some(7),
    };
    audio.audio.volume.value = -1.25;
    let ClipAudioGain::Constant { linear_gain } = inspect(&audio) else {
        panic!()
    };
    assert_eq!(
        linear_gain.as_str(),
        "-1.25",
        "no library/source validation or gain normalization"
    );
    let mut custom = constant.clone();
    custom.id = ClipId(43);
    custom.audio.volume.value = f32::INFINITY;
    custom.audio.volume.set_at(Time::ZERO, f32::INFINITY, true);
    custom.audio.volume.keyframes[0].time = Time(-1);
    assert_eq!(
        inspect(&custom),
        ClipAudioGain::Custom {},
        "malformed authored keys are not sampled or validated"
    );
    let mut invalid = constant.clone();
    invalid.id = ClipId(44);
    invalid.audio.volume.value = f32::INFINITY;
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let mut project = Project::default();
    project.timeline.tracks[0].clips = vec![constant, audio, custom, invalid];
    project.timeline.tracks[0].locked = true;
    app.doc = Document::new(project, None);
    app.state.selection = vec![ClipId(41)];
    app.state.playhead = Time::from_millis(600);
    app.state.timeline.range = Some((Time::from_millis(100), Time::from_millis(1200)));
    app.reopen_live_edit(None, "Gain read retains human typing");
    let mut session = Session::new(&app, "clip-gain-read-test".into()).unwrap();
    let first = read(&mut session, &mut app, &ctx, request(1));
    let before_ref = page(&first).document.clone();
    let rows = &page(&first).clips;
    assert_eq!(rows.len(), 4);
    assert_eq!(
        rows[0].audio_gain,
        Some(inspect(&app.root_project().timeline.tracks[0].clips[0]))
    );
    assert_eq!(
        rows[1].audio_gain,
        Some(inspect(&app.root_project().timeline.tracks[0].clips[1]))
    );
    assert_eq!(rows[2].audio_gain, Some(ClipAudioGain::Custom {}));
    assert_eq!(rows[3].audio_gain, Some(ClipAudioGain::Invalid {}));
    assert!(page(&first).busy);
    assert!(app.has_open_live_edit());
    app.doc
        .editor
        .apply_root_untracked(|p| p.timeline.tracks[0].clips[0].audio.volume.value = 0.5);
    assert_eq!(read(&mut session, &mut app, &ctx, request(1)), first);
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
    let Some(ClipAudioGain::Constant { linear_gain }) = &page(&fresh).clips[0].audio_gain else {
        panic!()
    };
    assert_eq!(linear_gain.as_str(), "0.5");
    assert!(app.has_open_live_edit());
    app.finish_live_edit(); // Explicit generated teardown, never inspection behavior.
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
