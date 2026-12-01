//! Bounded raw declarations/values, strict scalar wire and inert read lifecycle.
use super::*;
use crate::{
    EditorApp,
    automation::{protocol::*, session::Session},
    document::Document,
    settings::Settings,
};
use ct_model::{
    ClipId, ClipSource, MediaId, Project, Time,
    custom_color::{CustomColorPackage, CustomColorParameter, CustomColorProfile},
};
use egui::Context;
use serde_json::json;
use std::sync::Arc;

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
    let project = app.root_project().clone();
    let history = (
        app.doc.editor.owner(),
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    );
    let ui = (
        app.state.selection.clone(),
        app.state.playhead,
        app.state.timeline.range,
        app.doc.editor.path().to_vec(),
        app.has_open_live_edit(),
    );
    let reply = session.dispatch(app, ctx, request);
    assert_eq!(app.root_project(), &project);
    assert_eq!(
        (
            app.doc.editor.owner(),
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
            app.state.playhead,
            app.state.timeline.range,
            app.doc.editor.path().to_vec(),
            app.has_open_live_edit()
        ),
        ui
    );
    reply
}
fn clip(id: u64) -> Clip {
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(1000),
        ClipSource::Color([20, 40, 60, 255]),
        Time::ZERO,
        None,
    );
    clip.id = ClipId(id);
    clip
}

#[test]
fn color_parameter_read_bounds_missing_invalid_raw_wire_retry_busy_owner_and_history_are_exact() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let legacy = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
    let old: ClipInfo = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(old.color_effect, None);
    assert_eq!(serde_json::to_value(old).unwrap(), legacy);
    let none = json!({"state":"none"});
    assert_eq!(serde_json::to_value(inspect(&clip(1))).unwrap(), none);
    let package = CustomColorPackage {
        version: 1,
        profile: CustomColorProfile::ClipColorV1,
        name: "Generated raw metadata".into(),
        author: "Generated".into(),
        license: "MIT".into(),
        expression: Arc::from("rgb"),
        parameters: (0..5)
            .map(|index| CustomColorParameter {
                id: format!("p{index}"),
                label: format!("Parameter {index}"),
                min: 0.0,
                default: 0.0,
                max: 1.0,
            })
            .collect(),
        required_capabilities: Vec::new(),
    };
    let mut raw = clip(2);
    raw.source = ClipSource::Media {
        media: MediaId(777),
        video_stream: None,
        audio_stream: Some(9),
    };
    let mut effect = package.defaults();
    effect.enabled = false;
    effect.package.parameters[0].id = "界".repeat(11);
    effect.package.parameters[0].label = "💡".repeat(33);
    effect.package.parameters[0].min = 4.0;
    effect.package.parameters[0].default = -0.0;
    effect.package.parameters[0].max = -3.0;
    effect.package.parameters[1].max = f32::INFINITY;
    effect.values = vec![-0.0, f32::INFINITY, 0.5];
    raw.effects.custom_color = Some(effect);
    let summary = inspect(&raw);
    let ClipColorEffectInfo::Parameters {
        enabled,
        declared_count,
        value_count,
        items,
        items_truncated,
    } = &summary
    else {
        panic!()
    };
    assert!(!enabled);
    assert_eq!(
        (*declared_count, *value_count, *items_truncated),
        (U64(5), U64(3), true)
    );
    assert_eq!(items.len(), 4);
    assert_eq!(
        items.iter().map(|item| item.index).collect::<Vec<_>>(),
        vec![U64(0), U64(1), U64(2), U64(3)]
    );
    assert_eq!(
        items[0].id,
        ClipEffectText {
            text: "界".repeat(10),
            truncated: true
        }
    );
    assert_eq!(
        items[0].label,
        ClipEffectText {
            text: "💡".repeat(32),
            truncated: true
        }
    );
    assert!(!items[1].id.truncated && !items[1].label.truncated);
    assert_eq!(
        serde_json::to_value(&items[0].range).unwrap(),
        json!({"state":"finite","min":"4","default":"-0","max":"-3"})
    );
    assert_eq!(
        serde_json::to_value(&items[0].value).unwrap(),
        json!({"state":"finite","value":"-0"})
    );
    assert_eq!(items[1].range, ClipEffectRange::Invalid {});
    assert_eq!(items[1].value, ClipEffectValue::Invalid {});
    assert_eq!(
        serde_json::to_value(&items[2].value).unwrap(),
        json!({"state":"finite","value":"0.5"})
    );
    assert_eq!(items[3].value, ClipEffectValue::Missing {});
    let wire = serde_json::to_value(&summary).unwrap();
    assert_eq!(
        serde_json::from_value::<ClipColorEffectInfo>(wire.clone()).unwrap(),
        summary
    );
    for field in [
        "enabled",
        "declared_count",
        "value_count",
        "items",
        "items_truncated",
    ] {
        let mut bad = wire.clone();
        bad.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<ClipColorEffectInfo>(bad).is_err());
    }
    for bad in [
        json!({"state":"finite"}),
        json!({"state":"finite","value":0.5}),
        json!({"state":"finite","value":"1.0"}),
        json!({"state":"finite","value":"NaN"}),
        json!({"state":"missing","value":"0"}),
        json!({"state":"invalid","extra":true}),
    ] {
        assert!(serde_json::from_value::<ClipEffectValue>(bad).is_err());
    }
    let mut empty = raw.clone();
    empty.id = ClipId(3);
    let effect = empty.effects.custom_color.as_mut().unwrap();
    effect.package.parameters.clear();
    effect.values = vec![1.0; 6];
    assert_eq!(
        serde_json::to_value(inspect(&empty)).unwrap(),
        json!({"state":"parameters","enabled":false,"declared_count":"0","value_count":"6","items":[],"items_truncated":false})
    );
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let mut project = Project::default();
    project.timeline.tracks[0].clips = vec![clip(1), raw, empty];
    project.timeline.tracks[0].locked = true;
    app.doc = Document::new(project, None);
    app.state.selection = vec![ClipId(2)];
    app.state.playhead = Time(19);
    app.state.timeline.range = Some((Time(3), Time(17)));
    let undo_id = app.doc.editor.undo_id();
    app.reopen_live_edit(undo_id, "Color read keeps human typing");
    app.state.show_about = true;
    let mut session = Session::new(&app, "color-parameter-read-test".into()).unwrap();
    let first = read(&mut session, &mut app, &ctx, request(1));
    assert!(page(&first).busy);
    assert_eq!(
        page(&first).clips[0].color_effect,
        Some(ClipColorEffectInfo::None {})
    );
    assert_eq!(page(&first).clips[1].color_effect, Some(summary));
    let stale_ref = page(&first).document.clone();
    app.doc.editor.apply_root_untracked(|p| {
        p.timeline.tracks[0].clips[1]
            .effects
            .custom_color
            .as_mut()
            .unwrap()
            .values[0] = 0.25
    });
    assert_eq!(read(&mut session, &mut app, &ctx, request(1)), first);
    let mut stale = request(2);
    stale.document = Some(stale_ref);
    assert_eq!(
        read(&mut session, &mut app, &ctx, stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let fresh = read(&mut session, &mut app, &ctx, request(3));
    let Some(ClipColorEffectInfo::Parameters { items, .. }) = &page(&fresh).clips[1].color_effect
    else {
        panic!()
    };
    assert_eq!(
        serde_json::to_value(&items[0].value).unwrap(),
        json!({"state":"finite","value":"0.25"})
    );
    app.finish_live_edit();
    app.state.show_about = false; // Explicit fixture teardown.
    let counters = (
        app.doc.editor.identity_epoch(),
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
    );
    app.doc.editor = app.doc.editor.clone();
    assert_eq!(
        (
            app.doc.editor.identity_epoch(),
            app.doc.editor.revision(),
            app.doc.editor.undo_id(),
            app.doc.editor.redo_id()
        ),
        counters
    );
    for (sequence, expected) in [(4, Code::WrongDocument), (5, Code::Revoked)] {
        assert_eq!(
            read(&mut session, &mut app, &ctx, request(sequence))
                .result
                .unwrap_err()
                .code,
            expected
        );
    }
}
