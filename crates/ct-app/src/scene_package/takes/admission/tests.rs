use super::*;
use serde_json::json;

fn raw() -> Value {
    json!({
        "format":"scene-package","version":"1.0","kind":"shotlist","id":"package_a",
        "createdAt":"2026-11-11T10:00:00Z","generator":{"name":"Generated bridge test","version":"1"},
        "requiredFeatures":[],"optionalFeatures":[],"files":[],
        "origin":{"projectRef":"project_a","revision":"9"},
        "canvas":{"width":160,"height":90,"frameRate":{"num":30000,"den":1001},"sampleRate":48000},
        "scenes":[{"id":"scene_early","order":1,"title":"<i>Scene</i>\u{202e}"},{"id":"scene_late","order":8}],
        "shots":[
            {"id":"shot_later","revision":"s2","order":9,"title":"Later","instruction":"Do this","sceneId":"scene_early"},
            {"id":"shot_first","revision":"s1","order":1,"title":"<script>literal</script>","instruction":"e\u{301}\r\n\tðŸ’¾\u{200b}","sceneId":"scene_late","narrationText":" A\r\nB ","targetDuration":9007199254740991_u64}
        ]
    })
}
fn admitted() -> session::Plan {
    plan_from_snapshot(&shotlist::validate_snapshot(&raw()).unwrap()).unwrap()
}

#[test]
fn take_admission_restores_only_matching_exact_plan_identity() {
    let original = admitted();
    assert_eq!(validate_plan(&original).unwrap().raw, original.raw);
    let mut changed = original.clone();
    changed.package_id = "other".into();
    assert!(validate_plan(&changed).is_err());
    changed = original.clone();
    changed.project_ref = "other".into();
    assert!(validate_plan(&changed).is_err());
    changed = original.clone();
    changed.revision = "other".into();
    assert!(validate_plan(&changed).is_err());
    changed = original.clone();
    changed.canvas.width = 320;
    assert!(validate_plan(&changed).is_err());
    changed = original.clone();
    changed.canvas.frame_num = 30;
    assert!(validate_plan(&changed).is_err());
    changed = original.clone();
    changed.content_key[0] ^= 1;
    assert!(validate_plan(&changed).is_err());
    changed = original.clone();
    changed.shots[0].revision = "other".into();
    assert!(validate_plan(&changed).is_err());
    changed = original.clone();
    changed.shots.push(changed.shots[0].clone());
    assert!(validate_plan(&changed).is_err());
    changed = original.clone();
    changed.raw["shots"][0]["instruction"] = Value::Null;
    assert!(validate_plan(&changed).is_err());
    let mut claimed = shotlist::validate_snapshot(&original.raw).unwrap();
    claimed.content_key[0] ^= 1;
    assert!(plan_from_snapshot(&claimed).is_err());
}

#[test]
fn take_admission_guide_keeps_global_order_and_full_literal_foreign_text() {
    let plan = admitted();
    let view = guide_view(&plan, None).unwrap();
    assert_eq!(
        view.shots.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
        ["shot_first", "shot_later"]
    );
    assert_eq!(view.selected_shot.as_deref(), Some("shot_first"));
    assert_eq!(view.shots[0].scene.as_deref(), Some("scene_late"));
    assert_eq!(view.shots[1].scene.as_deref(), Some("<i>Scene</i>\u{202e}"));
    assert_eq!(view.shots[0].title, "<script>literal</script>");
    assert_eq!(view.shots[0].instruction, "e\u{301}\r\n\tðŸ’¾\u{200b}");
    assert_eq!(view.shots[0].narration.as_deref(), Some(" A\r\nB "));
    assert_eq!(view.shots[0].target_flicks, Some(9_007_199_254_740_991));
    assert_eq!(view.format.fps_num, 30000);
    assert_eq!(view.format.fps_den, 1001);
    assert_eq!(
        guide_view(&plan, Some("shot_later"))
            .unwrap()
            .selected_shot
            .as_deref(),
        Some("shot_later")
    );
    assert_eq!(
        guide_view(&plan, Some("missing"))
            .unwrap()
            .selected_shot
            .as_deref(),
        Some("shot_first")
    );
}

#[test]
fn take_admission_preserves_unknown_minor_data_and_treats_revisions_as_opaque() {
    let mut input = raw();
    input["version"] = json!("1.1");
    input["canvas"]["future"] = json!({"literal":"  keep\r\n "});
    input["shots"][0]["future"] = json!({"order":-1});
    let snapshot = shotlist::validate_snapshot(&input).unwrap();
    let plan = plan_from_snapshot(&snapshot).unwrap();
    assert_eq!(plan.raw, input);
    assert_eq!(validate_plan(&plan).unwrap().raw, input);
    let mut older_label = input;
    older_label["origin"]["revision"] = json!("1");
    let earlier = plan_from_snapshot(&shotlist::validate_snapshot(&older_label).unwrap()).unwrap();
    assert_eq!(earlier.revision, "1");
    assert_eq!(
        guide_view(&earlier, None).unwrap().shots[0].instruction,
        guide_view(&plan, None).unwrap().shots[0].instruction
    );
}

#[cfg(windows)]
#[test]
fn take_admission_session_projection_marks_recovery_and_keeps_removed_bindings() {
    use std::{fs, sync::atomic::AtomicBool};
    let cancel = AtomicBool::new(false);
    let dir = tempfile::tempdir().unwrap();
    let mut session = session::Session::initialize(dir.path(), &admitted(), &cancel).unwrap();
    let first = session.reserve("shot_first", None, &cancel).unwrap();
    let incomplete = session.reserve("shot_later", None, &cancel).unwrap();
    assert_eq!(
        session_view(&session).takes[0].state,
        panel::TakeState::RecoveryRequired
    );
    fs::write(
        session.paths(&first.id).unwrap().project,
        b"owned synthetic checkpoint",
    )
    .unwrap();
    session
        .mark_started(&first.id, "2026-11-11T10:01:00Z", &cancel)
        .unwrap();
    session.complete(&first.id, &cancel).unwrap();
    session.prefer(&first.id, &cancel).unwrap();
    let mut revised = raw();
    revised["origin"]["revision"] = json!("10");
    revised["shots"][1]["revision"] = json!("s2");
    let next = plan_from_snapshot(&shotlist::validate_snapshot(&revised).unwrap()).unwrap();
    session.update_plan(&next, &cancel).unwrap();
    let view = session_view(&session);
    assert_eq!(view.takes[0].binding, panel::BindingState::Revised);
    assert_eq!(view.takes[0].state, panel::TakeState::Kept);
    assert_eq!(view.takes[0].shot_revision, "s1");
    assert!(view.takes[0].preferred && view.takes[0].can_open);
    assert_eq!(view.takes[1].state, panel::TakeState::RecoveryRequired);
    assert!(!view.takes[1].can_open);
    revised["origin"]["revision"] = json!("11");
    revised["shots"].as_array_mut().unwrap().remove(1);
    let next = plan_from_snapshot(&shotlist::validate_snapshot(&revised).unwrap()).unwrap();
    session.update_plan(&next, &cancel).unwrap();
    session.discard(&incomplete.id, &cancel).unwrap();
    let view = session_view(&session);
    assert_eq!(view.takes[0].binding, panel::BindingState::Removed);
    assert_eq!(view.takes[0].shot_id, "shot_first");
    assert_eq!(view.takes[0].number, first.number);
    assert_eq!(view.takes[1].state, panel::TakeState::Discarded);
    assert_eq!(view.folder, session.root());
}
