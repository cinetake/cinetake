use super::*;
use crate::automation::protocol::*;
use serde_json::json;

#[test]
fn watermark_wire_is_closed_required_nullable_and_missing_outer_stays_unavailable() {
    let none = json!({"kind":"none"});
    assert_eq!(
        serde_json::to_value(serde_json::from_value::<WatermarkInfo>(none.clone()).unwrap())
            .unwrap(),
        none
    );
    let saved = json!({"kind":"saved","enabled":false,"anchor":"center","size":null,"opacity":"-0","margin":"-7000","path_present":true});
    for anchor in [
        "top_left",
        "top_right",
        "bottom_left",
        "bottom_right",
        "center",
    ] {
        let mut valid = saved.clone();
        valid["anchor"] = json!(anchor);
        let decoded: WatermarkInfo = serde_json::from_value(valid.clone()).unwrap();
        assert_eq!(serde_json::to_value(decoded).unwrap(), valid);
    }
    for field in saved.as_object().unwrap().keys() {
        let mut missing = saved.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<WatermarkInfo>(missing).is_err());
    }
    for field in ["size", "opacity", "margin"] {
        for value in [
            json!(0),
            json!(true),
            json!("NaN"),
            json!("inf"),
            json!("1.0"),
        ] {
            let mut invalid = saved.clone();
            invalid[field] = value;
            assert!(serde_json::from_value::<WatermarkInfo>(invalid).is_err());
        }
    }
    for value in [
        json!(null),
        json!(0),
        json!("TopLeft"),
        json!("top-left"),
        json!("unknown"),
    ] {
        let mut invalid = saved.clone();
        invalid["anchor"] = value;
        assert!(serde_json::from_value::<WatermarkInfo>(invalid).is_err());
    }
    for field in ["enabled", "path_present"] {
        for value in [json!(null), json!(0), json!("false")] {
            let mut invalid = saved.clone();
            invalid[field] = value;
            assert!(serde_json::from_value::<WatermarkInfo>(invalid).is_err());
        }
    }
    for field in ["path", "name", "filename", "exists", "ready", "hash"] {
        for value in [saved.clone(), none.clone()] {
            let mut extra = value;
            extra[field] = json!("forbidden metadata");
            assert!(serde_json::from_value::<WatermarkInfo>(extra).is_err());
        }
    }
    let old = json!({"document":{"token":"owned-watermark-read","instance":"1","epoch":"2","revision":"3","focus":[]},"name":"Owned","dirty":false,"canvas":[640,360],"clip_count":"0","marker_count":"0","clips":[],"markers":[],"next_clip_offset":null,"next_marker_offset":null,"selected_clips":[],"selection_truncated":false,"scope_locked":false,"busy":false,"can_undo":false,"can_redo":false});
    let decoded: Inspection = serde_json::from_value(old.clone()).unwrap();
    assert_eq!(decoded.watermark, None);
    assert!(
        serde_json::to_value(decoded)
            .unwrap()
            .get("watermark")
            .is_none()
    );
    let mut present = old;
    present["watermark"] = none;
    let decoded: Inspection = serde_json::from_value(present.clone()).unwrap();
    assert_eq!(decoded.watermark, Some(WatermarkInfo::None {}));
    assert_eq!(
        serde_json::to_value(decoded).unwrap()["watermark"],
        present["watermark"]
    );
}

#[test]
fn watermark_projection_keeps_raw_scalars_string_presence_and_read_history_with_owner_revocation() {
    use crate::{EditorApp, automation::session::Session, settings::Settings};
    use ct_model::project::{Anchor, Watermark};
    use egui::Context;
    use std::path::PathBuf;

    if crate::isolated_ui_test::run() {
        return;
    }
    assert_eq!(WatermarkInfo::from_saved(None), WatermarkInfo::None {});
    for (anchor, tag) in Anchor::ALL.into_iter().zip([
        "top_left",
        "top_right",
        "bottom_left",
        "bottom_right",
        "center",
    ]) {
        for path in [
            PathBuf::new(),
            PathBuf::from(" "),
            PathBuf::from("private-unread-watermark-name.png"),
        ] {
            let saved = Watermark {
                enabled: false,
                path: path.clone(),
                anchor,
                size: -0.0,
                opacity: 2.5,
                margin: -7000.0,
            };
            let before = (
                saved.size.to_bits(),
                saved.opacity.to_bits(),
                saved.margin.to_bits(),
            );
            let wire = serde_json::to_value(WatermarkInfo::from_saved(Some(&saved))).unwrap();
            assert_eq!(
                wire,
                json!({"kind":"saved","enabled":false,"anchor":tag,"size":"-0","opacity":"2.5","margin":"-7000","path_present":!path.as_os_str().is_empty()})
            );
            assert!(!wire.to_string().contains("private-unread-watermark-name"));
            assert_eq!(
                (
                    saved.size.to_bits(),
                    saved.opacity.to_bits(),
                    saved.margin.to_bits()
                ),
                before
            );
        }
    }
    let saved = Watermark {
        enabled: true,
        path: PathBuf::new(),
        anchor: Anchor::Center,
        size: f32::from_bits(0x7fc00029),
        opacity: -0.0,
        margin: f32::NEG_INFINITY,
    };
    assert_eq!(
        serde_json::to_value(WatermarkInfo::from_saved(Some(&saved))).unwrap(),
        json!({"kind":"saved","enabled":true,"anchor":"center","size":null,"opacity":"-0","margin":null,"path_present":false})
    );
    assert_eq!(saved.size.to_bits(), 0x7fc00029);
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    app.doc
        .editor
        .apply_root_untracked(|project| project.settings.watermark = Some(saved));
    let mut session = Session::new(&app, "owned-watermark-read-fixture".into()).unwrap();
    let before = format!("{:?}", app.root_project());
    let history = (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
        app.doc.editor.identity_epoch(),
    );
    let mut request = Request {
        version: API_VERSION,
        sequence: U64(1),
        document: None,
        command: Command::Inspect {
            clip_offset: U64(0),
            marker_offset: U64(0),
            limit: 1,
        },
    };
    let Outcome::Inspection(read) = session
        .dispatch(&mut app, &ctx, request.clone())
        .result
        .unwrap()
    else {
        panic!("existing Inspect route")
    };
    assert_eq!(
        read.watermark,
        Some(WatermarkInfo::from_saved(
            app.root_project().settings.watermark.as_ref()
        ))
    );
    request.sequence = U64(2);
    request.document = Some(read.document);
    assert!(matches!(
        session.dispatch(&mut app, &ctx, request.clone()).result,
        Ok(Outcome::Inspection(_))
    ));
    assert_eq!(format!("{:?}", app.root_project()), before);
    assert_eq!(
        (
            app.doc.editor.revision(),
            app.doc.editor.undo_id(),
            app.doc.editor.redo_id(),
            app.doc.is_dirty(),
            app.doc.editor.identity_epoch()
        ),
        history
    );
    let replacement = app.doc.editor.clone();
    let previous = std::mem::replace(&mut app.doc.editor, replacement);
    request.sequence = U64(3);
    request.document = Some(session.document_ref(&app));
    assert_eq!(
        session
            .dispatch(&mut app, &ctx, request.clone())
            .result
            .unwrap_err()
            .code,
        Code::WrongDocument
    );
    app.doc.editor = previous;
    assert_eq!(
        session
            .dispatch(&mut app, &ctx, request)
            .result
            .unwrap_err()
            .code,
        Code::Revoked
    );
}
