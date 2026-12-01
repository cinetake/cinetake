use super::super::manifest::validate;
use super::*;
use serde_json::{Value, json};

fn raw() -> Value {
    json!({
        "format":"scene-package","version":"1.0","kind":"shotlist",
        "id":"pkg_seven","createdAt":"2026-11-11T10:00:00Z",
        "generator":{"name":"Owned guide fixture","version":"1"},
        "requiredFeatures":[],"optionalFeatures":[],
        "origin":{"projectRef":"project_a","revision":"7"},"language":"de-DE",
        "canvas":{"width":160,"height":90,"frameRate":{"num":30,"den":1},"sampleRate":48000},
        "files":[],
        "scenes":[{"id":"late","order":2,"title":"Later"},{"id":"early","order":1,"title":"Earlier"}],
        "shots":[
            {"id":"s3","order":3,"revision":"1","title":"Close","instruction":"Close the project.","sceneId":"late"},
            {"id":"s1","order":1,"revision":"1","title":"Open","instruction":"Open the project.","sceneId":"late"},
            {"id":"s2","order":2,"revision":"1","title":"Save","instruction":"Save the project.","sceneId":"early"}
        ]
    })
}
fn admitted(raw: &Value) -> Arc<Manifest> {
    Arc::new(validate(&serde_json::to_vec(raw).unwrap()).expect("owned schema-valid fixture"))
}
fn shot<'a>(raw: &'a mut Value, id: &str) -> &'a mut Value {
    raw["shots"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|s| s["id"] == id)
        .unwrap()
}
fn with_reference(mut raw: Value) -> Value {
    raw["files"] = json!([{"path":"media/ref.png","bytes":1,"sha256":"a".repeat(64)}]);
    raw["media"] = json!([{
        "id":"ref","kind":"image","path":"media/ref.png","width":16,"height":16,"hasAlpha":false,
        "provenance":{"status":"unknown","reasons":[]},
        "rights":{"redistributable":false,"license":"undeclared","source":"Owned fixture"}
    }]);
    shot(&mut raw, "s2")["referenceMediaId"] = json!("ref");
    raw
}

#[test]
fn global_shot_order_and_complete_raw_foreign_fields_survive_display() {
    let mut source = with_reference(raw());
    let literal = "<b>Export</b> & <script>alert(1)</script>";
    let instruction = format!(
        "[Export](https://example.invalid) **literal** {}💾\u{200b}",
        "x".repeat(2105)
    );
    let narration = "Zeile\r\nmit CRLF\tund Tab";
    shot(&mut source, "s1")["title"] = json!(literal);
    shot(&mut source, "s1")["instruction"] = json!(&instruction);
    shot(&mut source, "s1")["narrationText"] = json!(narration);
    shot(&mut source, "s1")["targetDuration"] = json!(3_528_000_000u64);
    let manifest = admitted(&source);
    let guide = Guide::new(manifest.clone());
    assert_eq!(
        (0..guide.len())
            .map(|i| guide.shot_at(i).unwrap().id.as_str())
            .collect::<Vec<_>>(),
        ["s1", "s2", "s3"]
    );
    assert_eq!(
        guide.scene_for(guide.selected_shot().unwrap()).unwrap().id,
        "late"
    );
    let shown = guide.selected_shot().unwrap();
    assert_eq!(shown.instruction, instruction);
    assert_eq!(shown.narration_text.as_deref(), Some(narration));
    assert_eq!(shown.target_duration.unwrap().ticks(), 3_528_000_000);
    assert_eq!(manifest.ignored_media, 1);
    assert!(guide.shot_at(1).unwrap().reference_media_id.is_some());
    assert_eq!(
        display_text(literal, false),
        format!("\u{2068}{literal}\u{2069}")
    );
    assert_eq!(
        display_text(narration, true),
        "\u{2068}Zeile\nmit CRLF�und Tab\u{2069}"
    );
    assert!(display_text(&instruction, true).contains(&instruction));
    assert_eq!(manifest.raw, source, "display never rewrites the model");
}

#[test]
fn control_and_bidi_sanitizer_is_field_local_without_replacing_zero_width_text() {
    assert_eq!(
        display_text("Rechnung \u{202e}fdp.exe\u{202c}", false),
        "\u{2068}Rechnung �fdp.exe�\u{2069}"
    );
    assert_eq!(
        display_text("Farbe\u{1b}[31mrot\u{1b}[0m\u{7}", false),
        "\u{2068}Farbe�[31mrot�[0m�\u{2069}"
    );
    assert_eq!(
        display_text("a\r\nb\rc\nd\t", false),
        "\u{2068}a��b�c�d�\u{2069}"
    );
    assert_eq!(
        display_text("a\r\nb\rc\nd\t", true),
        "\u{2068}a\nb�c\nd�\u{2069}"
    );
    let mut controls = String::new();
    for n in (0..=31)
        .chain(127..=159)
        .chain(0x202a..=0x202e)
        .chain(0x2066..=0x2069)
    {
        controls.push(char::from_u32(n).unwrap());
    }
    let sanitized = display_text(&controls, false);
    assert_eq!(
        sanitized,
        format!("\u{2068}{}\u{2069}", "�".repeat(controls.chars().count()))
    );
    assert_eq!(
        display_text("💾\u{200b}\u{200e}\u{061c}", false),
        "\u{2068}💾\u{200b}\u{200e}\u{061c}\u{2069}"
    );
}

#[test]
fn exact_noop_keeps_original_manifest_package_selection_and_ignored_text() {
    let original = admitted(&raw());
    let mut guide = Guide::new(original.clone());
    guide.select("s2");
    let mut candidate = raw();
    candidate["id"] = json!("another_transport_id");
    candidate["createdAt"] = json!("2026-11-12T11:00:00+01:00");
    candidate["generator"]["version"] = json!("2");
    candidate["extensions"] = json!({"org.example":{"literal":"ignored\u{202e}"}});
    shot(&mut candidate, "s1")["extensions"] = json!({"org.example":{"note":"not guide content"}});
    candidate["shots"].as_array_mut().unwrap().reverse();
    candidate["scenes"].as_array_mut().unwrap().reverse();
    assert_eq!(
        guide.apply_confirmed(admitted(&candidate)),
        UpdateDecision::NoOp
    );
    assert!(Arc::ptr_eq(&guide.manifest, &original));
    assert_eq!(guide.selected_shot().unwrap().id, "s2");
    assert_eq!(guide.manifest().raw, raw());
}

#[test]
fn opaque_forward_and_backward_updates_keep_binding_snapshots_and_selection() {
    let previous = admitted(&raw());
    let mut guide = Guide::new(previous.clone());
    guide.select("s3");
    let removed_binding = guide.binding_snapshot().unwrap();
    guide.select("s2");
    let revised_binding = guide.binding_snapshot().unwrap();
    let mut candidate = raw();
    candidate["origin"]["revision"] = json!("8");
    candidate["shots"]
        .as_array_mut()
        .unwrap()
        .retain(|s| s["id"] != "s3");
    shot(&mut candidate, "s2")["order"] = json!(3);
    shot(&mut candidate, "s2")["revision"] = json!("2");
    shot(&mut candidate, "s2")["instruction"] = json!("Save under a new name.");
    candidate["shots"].as_array_mut().unwrap().push(json!({"id":"s4","order":2,"revision":"1","title":"Check","instruction":"Check the result."}));
    let UpdateDecision::Update(delta) = guide.apply_confirmed(admitted(&candidate)) else {
        panic!("expected confirmed update")
    };
    assert_eq!(delta.added, ["s4"]);
    assert_eq!(delta.removed, ["s3"]);
    assert_eq!(
        delta.revised,
        vec![RevisedShot {
            shot_id: "s2".into(),
            from: "1".into(),
            to: "2".into(),
            fields: vec![Field::Instruction]
        }]
    );
    assert!(
        delta
            .presentation
            .iter()
            .any(|c| c.subject == Subject::Shot("s2".into()) && c.field == Field::Order)
    );
    assert_eq!(guide.selected_index(), Some(2));
    assert_eq!(
        guide.binding_status(&removed_binding),
        BindingStatus::Removed
    );
    assert_eq!(
        guide.binding_status(&revised_binding),
        BindingStatus::Revised {
            current_revision: "2".into()
        }
    );
    assert_eq!(removed_binding.shot_id, "s3");
    assert_eq!(revised_binding.shot_revision, "1");
    assert_eq!(revised_binding.package_id, "pkg_seven");
    assert_eq!(revised_binding.origin_revision, "7");
    assert_eq!(revised_binding.canvas.width, 160);
    let current_binding = guide.binding_snapshot().unwrap();
    assert_eq!(current_binding.shot_revision, "2");
    assert!(
        matches!(guide.apply_confirmed(previous), UpdateDecision::Update(_)),
        "revision tokens have no freshness ordering"
    );
    assert_eq!(
        guide.binding_status(&revised_binding),
        BindingStatus::Current
    );
    assert_eq!(
        guide.binding_status(&current_binding),
        BindingStatus::Revised {
            current_revision: "1".into()
        }
    );
}

#[test]
fn inconsistent_updates_and_other_projects_cannot_replace_the_guide() {
    let original = admitted(&raw());
    let mut guide = Guide::new(original.clone());
    guide.select("s2");
    let mut other = raw();
    other["origin"]["projectRef"] = json!("separate_project");
    assert_eq!(
        guide.apply_confirmed(admitted(&other)),
        UpdateDecision::Separate
    );
    for (field, value) in [
        ("instruction", json!("Changed.")),
        ("narrationText", json!("New narration")),
        ("targetDuration", json!(1)),
    ] {
        let mut changed = raw();
        shot(&mut changed, "s1")[field] = value;
        assert_eq!(
            guide.apply_confirmed(admitted(&changed)),
            UpdateDecision::Refused(vec![UpdateRefusal::SameOriginRevision])
        );
        changed["origin"]["revision"] = json!("9");
        let UpdateDecision::Refused(reasons) = guide.apply_confirmed(admitted(&changed)) else {
            panic!("unchanged shot revision must refuse")
        };
        assert!(
            matches!(&reasons[..],[UpdateRefusal::UnchangedShotRevision{shot_id,revision,..}] if shot_id=="s1"&&revision=="1")
        );
        assert!(Arc::ptr_eq(&guide.manifest, &original));
        assert_eq!(guide.selected_shot().unwrap().id, "s2");
    }
    let mut language = raw();
    language["language"] = json!("en-US");
    assert_eq!(
        guide.decision(&admitted(&language)),
        UpdateDecision::Refused(vec![UpdateRefusal::SameOriginRevision])
    );
}

#[test]
fn presentation_changes_report_scene_language_canvas_reference_and_file_hash() {
    let before = with_reference(raw());
    let guide = Guide::new(admitted(&before));
    let mut after = before;
    after["origin"]["revision"] = json!("revision-backwards-is-opaque");
    after["language"] = json!("en-US");
    after["canvas"]["width"] = json!(320);
    after["scenes"] = json!([{"id":"late","order":1,"title":"Changed scene"},{"id":"new_scene","order":3,"title":"New"}]);
    shot(&mut after, "s2")["sceneId"] = json!("late");
    shot(&mut after, "s2")["title"] = json!("Presentation only");
    shot(&mut after, "s2")
        .as_object_mut()
        .unwrap()
        .remove("referenceMediaId");
    after["files"][0]["sha256"] = json!("b".repeat(64));
    let UpdateDecision::Update(delta) = guide.decision(&admitted(&after)) else {
        panic!("presentation-only update")
    };
    assert!(delta.revised.is_empty());
    assert!(delta.canvas_changed);
    for (subject, field) in [
        (Subject::Guide, Field::Language),
        (Subject::Guide, Field::Canvas),
        (Subject::Scene("late".into()), Field::Title),
        (Subject::Scene("late".into()), Field::Order),
        (Subject::Scene("early".into()), Field::Presence),
        (Subject::Scene("new_scene".into()), Field::Presence),
        (Subject::Shot("s2".into()), Field::Scene),
        (Subject::Shot("s2".into()), Field::Title),
        (Subject::Shot("s2".into()), Field::Reference),
        (Subject::File("media/ref.png".into()), Field::FileHash),
    ] {
        assert!(
            delta
                .presentation
                .iter()
                .any(|c| c.subject == subject && c.field == field),
            "{subject:?} {field:?}"
        );
    }
}

#[test]
fn newer_minor_ignored_members_do_not_change_supported_guide_content() {
    let mut previous = raw();
    previous["version"] = json!("1.1");
    let original = admitted(&previous);
    let mut guide = Guide::new(original.clone());
    let mut next = previous;
    next["canvas"]["futureNote"] = json!("unsupported descriptive value");
    shot(&mut next, "s1")["futureNote"] = json!("not a known guide field");
    assert_eq!(guide.apply_confirmed(admitted(&next)), UpdateDecision::NoOp);
    assert!(Arc::ptr_eq(&guide.manifest, &original));
}
#[test]
fn optional_cells_and_changed_opaque_revision_keep_their_distinct_meanings() {
    let mut before = raw();
    before.as_object_mut().unwrap().remove("scenes");
    for shot in before["shots"].as_array_mut().unwrap() {
        shot.as_object_mut().unwrap().remove("sceneId");
    }
    let guide = Guide::new(admitted(&before));
    let mut equivalent = before.clone();
    equivalent["scenes"] = json!([]);
    assert_eq!(guide.decision(&admitted(&equivalent)), UpdateDecision::NoOp);
    equivalent["origin"]["revision"] = json!("older-looking-token");
    assert_eq!(
        guide.decision(&admitted(&equivalent)),
        UpdateDecision::Update(UpdateDelta::default())
    );
    let mut changed = before.clone();
    shot(&mut changed, "s1")["narrationText"] = json!(" ");
    changed["origin"]["revision"] = json!("next");
    assert!(
        matches!(
            guide.decision(&admitted(&changed)),
            UpdateDecision::Refused(_)
        ),
        "reader must not trim a literal field into absence"
    );
    shot(&mut changed, "s1")["narrationText"] = Value::Null;
    assert!(
        validate(&serde_json::to_vec(&changed).unwrap()).is_err(),
        "null is not admitted as an absent string"
    );
}
