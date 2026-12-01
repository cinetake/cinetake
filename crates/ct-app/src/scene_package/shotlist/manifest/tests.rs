use super::{json as strict, validate};
use serde_json::{Value, json};

fn fixture() -> Value {
    json!({
        "format":"scene-package", "version":"1.0", "kind":"shotlist", "id":"package_a",
        "createdAt":"2024-02-29T12:34:56.123456789+01:00", "generator":{"name":"Generated test", "version":"1"},
        "requiredFeatures":[], "optionalFeatures":[], "files":[],
        "origin":{"projectRef":"project_a", "revision":"r:01"}, "language":"de-DE",
        "canvas":{"width":1920,"height":1080,"frameRate":{"num":30000,"den":1001},"sampleRate":48000},
        "scenes":[{"id":"scene_b","order":2,"title":"B"},{"id":"scene_a","order":1,"title":"A"}],
        "shots":[
            {"id":"shot_b","revision":"2","order":9,"sceneId":"scene_a","title":"B","instruction":"Second"},
            {"id":"shot_a","revision":"1","order":1,"sceneId":"scene_b","title":"A","instruction":"First"}
        ]
    })
}

fn bytes(value: &Value) -> Vec<u8> {
    serde_json::to_vec(value).unwrap()
}
fn has_code(value: &Value, code: &str) {
    let report = validate(&bytes(value)).unwrap_err();
    assert!(!report.accepted);
    assert!(
        report.issues.iter().any(|issue| issue.code == code),
        "{report:?}"
    );
}
fn still(value: &mut Value) {
    value["files"] = json!([{"path":"media/ref.png","bytes":3,"sha256":"00".repeat(32)}]);
    value["media"] = json!([{
        "id":"reference", "kind":"image", "path":"media/ref.png", "width":32,"height":16,"hasAlpha":false,
        "provenance":{"status":"unknown","reasons":[]}, "rights":{"redistributable":false,"license":"unknown","source":"generated fixture"}
    }]);
    value["shots"][0]["referenceMediaId"] = json!("reference");
}

#[test]
fn shotlist_manifest_preserves_raw_text_order_and_exact_time() {
    let mut input = fixture();
    let text = "<script>raw</script>\r\n\t\u{202e}💾e\u{301}\u{200b}";
    input["shots"][0]["instruction"] = json!(text);
    input["shots"][0]["targetDuration"] = json!(9_007_199_254_740_991_u64);
    input["shots"][0]["narrationText"] = json!(" Narration\r\n ");
    let parsed = validate(&bytes(&input)).unwrap();
    assert_eq!(parsed.raw, input);
    assert_eq!(parsed.shots[0].id, "shot_b");
    assert_eq!(parsed.scenes[0].id, "scene_b");
    assert_eq!(parsed.shots[0].instruction, text);
    assert_eq!(
        parsed.shots[0].target_duration.unwrap().ticks(),
        9_007_199_254_740_991
    );
    assert_eq!(parsed.revision, "r:01");
    assert_eq!(parsed.canvas.frame_rate.num, 30000);
    assert!(parsed.report.valid && parsed.report.accepted);
    assert!(parsed.report.issues.iter().any(|i| i.code == "PRF-010"));
    assert!(
        parsed
            .report
            .not_performed
            .iter()
            .any(|s| s.contains("MED-001"))
    );
}

#[test]
fn shotlist_json_exact_decimal_bound_and_underflow_are_token_rules() {
    for token in [
        "9007199254740991.0",
        "90071992547409910e-1",
        "-9007199254740991",
        "0e999",
        "1e-400",
        "4.9406564584124654e-324",
    ] {
        assert!(
            strict::parse(format!("{{\"org.example\":{token}}}").as_bytes()).is_ok(),
            "{token}"
        );
    }
    for (token, code) in [
        ("9007199254740992.0", "JSON-007"),
        ("9007199254740991.000000001", "JSON-007"),
        ("90071992547409915e-1", "JSON-007"),
        ("1e20", "JSON-007"),
        ("-1e-999", "JSON-013"),
        ("-0", "JSON-013"),
        ("-0.0", "JSON-013"),
        ("-0e0", "JSON-013"),
    ] {
        let error = strict::parse(format!("{{\"org.example\":{token}}}").as_bytes())
            .err()
            .unwrap();
        assert_eq!(error.code, code, "{token}");
    }
    assert!(strict::parse(format!("0.{}", "0".repeat(62)).as_bytes()).is_ok());
    assert_eq!(
        strict::parse(format!("0.{}", "0".repeat(63)).as_bytes())
            .err()
            .unwrap()
            .code,
        "JSON-007"
    );
}

#[test]
fn shotlist_json_integer_spelling_survives_binary64_conversion() {
    let text = String::from_utf8(bytes(&fixture())).unwrap();
    for token in ["1920.0", "192e1", "1e-400"] {
        let changed = text.replace("\"width\":1920", &format!("\"width\":{token}"));
        assert_ne!(changed, text);
        let report = validate(changed.as_bytes()).unwrap_err();
        assert!(
            report
                .issues
                .iter()
                .any(|i| i.code == "JSON-012" && i.pointer == "/canvas/width"),
            "{report:?}"
        );
    }
}

#[test]
fn shotlist_json_grammar_unicode_and_duplicates_are_checked_before_maps() {
    for (input, code) in [
        (b"\xef\xbb\xbf{}".as_slice(), "JSON-002"),
        (b"\xff", "JSON-001"),
        (br#"{"x":1,"\u0078":2}"#, "JSON-004"),
        (br#"{"x":{"a":1,"a":2}}"#, "JSON-004"),
        (br#""\ud800""#, "JSON-005"),
        (br#""\udc00""#, "JSON-005"),
        (br#""\ud800\u1234""#, "JSON-005"),
        (b"{} false", "JSON-003"),
        (b"[01]", "JSON-003"),
        (b"[1,]", "JSON-003"),
        (b"{\"a\":1,}", "JSON-003"),
    ] {
        assert_eq!(strict::parse(input).err().unwrap().code, code);
    }
    let paired = strict::parse(br#""\ud83d\udcbe""#).unwrap();
    assert_eq!(paired.value.as_str(), Some("💾"));
}

#[test]
fn shotlist_json_container_and_unescaped_string_limits_are_exact() {
    assert!(strict::parse(format!("{}0{}", "[".repeat(32), "]".repeat(32)).as_bytes()).is_ok());
    assert_eq!(
        strict::parse(format!("{}0{}", "[".repeat(33), "]".repeat(33)).as_bytes())
            .err()
            .unwrap()
            .code,
        "JSON-006"
    );
    assert!(strict::parse(format!("\"{}\"", "💾".repeat(16384)).as_bytes()).is_ok());
    assert_eq!(
        strict::parse(format!("\"{}x\"", "💾".repeat(16384)).as_bytes())
            .err()
            .unwrap()
            .code,
        "JSON-008"
    );
    assert!(strict::parse(format!("[{}0]", "0,".repeat(99999)).as_bytes()).is_ok());
    assert_eq!(
        strict::parse(format!("[{}0]", "0,".repeat(100000)).as_bytes())
            .err()
            .unwrap()
            .code,
        "JSON-011"
    );
    assert_eq!(
        strict::parse(&vec![b' '; 16 * 1024 * 1024 + 1])
            .err()
            .unwrap()
            .code,
        "JSON-010"
    );
    // Ten individually legal arrays still exceed the shared value budget.
    let inner = format!("[{}0]", "0,".repeat(99999));
    let too_many = format!("[{}]", vec![inner; 10].join(","));
    assert_eq!(
        strict::parse(too_many.as_bytes()).err().unwrap().code,
        "JSON-009"
    );
}

#[test]
fn shotlist_manifest_unknown_minor_data_are_preserved_but_required_features_refuse() {
    let mut input = fixture();
    input["canvas"]["future"] = json!({"field":1});
    has_code(&input, "SCH-001");
    input["version"] = json!("1.1");
    input["optionalFeatures"] = json!(["vendor.future"]);
    input["extensions"] = json!({"org.example":{"key":" value "}});
    let accepted = validate(&bytes(&input)).unwrap();
    assert_eq!(accepted.raw, input);
    for code in ["VER-002", "SCH-002", "RDR-003"] {
        assert!(accepted.report.issues.iter().any(|i| i.code == code));
    }
    input["requiredFeatures"] = json!(["other.future"]);
    let refused = validate(&bytes(&input)).unwrap_err();
    assert!(refused.valid && !refused.accepted);
    assert!(refused.issues.iter().any(|i| i.code == "RDR-001"));
    input["shots"][0]["order"] = json!(-1);
    let invalid = validate(&bytes(&input)).unwrap_err();
    assert!(!invalid.valid);
    assert!(invalid.issues.iter().any(|i| i.code == "SCH-001"));
    assert!(!invalid.issues.iter().any(|i| i.code == "RDR-001"));
}

#[test]
fn shotlist_manifest_other_kinds_never_claim_cross_kind_conformance() {
    let mut input = fixture();
    input["kind"] = json!("recording");
    let report = validate(&bytes(&input)).unwrap_err();
    assert!(!report.valid && !report.accepted);
    assert!(report.issues.iter().any(|i| i.code == "PRF-001"));
    assert!(report.not_performed.iter().any(|s| s.contains("recording")));
    input["id"] = json!("invalid id");
    has_code(&input, "SCH-001");
    input["version"] = json!("2.0");
    has_code(&input, "VER-001");
}

#[test]
fn shotlist_manifest_global_orders_references_and_calendar_are_admitted() {
    let original = fixture();
    let mut input = original.clone();
    input["shots"][1]["order"] = json!(9);
    has_code(&input, "SEM-027");
    input = original.clone();
    input["shots"][1]["id"] = json!("shot_b");
    has_code(&input, "SEM-001");
    input = original.clone();
    input["shots"][1]["sceneId"] = json!("missing");
    has_code(&input, "SEM-027");
    input = original.clone();
    input["shots"][1]["referenceMediaId"] = json!("missing");
    has_code(&input, "SEM-004");
    input = original.clone();
    input["createdAt"] = json!("2023-02-29T12:00:00Z");
    has_code(&input, "SEM-031");
    input = original.clone();
    input["canvas"]["sampleRate"] = json!(44101);
    has_code(&input, "SCH-001");
    input = original;
    input["canvas"]["frameRate"] = json!({"num":120,"den":1});
    has_code(&input, "SCH-001");
}

#[test]
fn shotlist_manifest_inventory_and_media_metadata_are_checked_without_payload() {
    let mut input = fixture();
    still(&mut input);
    let accepted = validate(&bytes(&input)).unwrap();
    assert_eq!(accepted.ignored_media, 1);
    assert_eq!(accepted.files[0].bytes, 3);
    assert_eq!(accepted.files[0].sha256, [0; 32]);
    assert!(accepted.report.issues.iter().any(|i| i.code == "PRF-011"));
    let mut changed = input.clone();
    changed["files"][0]["path"] = json!("media/Ref.png");
    has_code(&changed, "SEM-003");
    changed = input.clone();
    changed["files"][0]["path"] = json!("media/CON.png");
    has_code(&changed, "SEM-002");
    changed = input.clone();
    changed["media"][0]["width"] = json!(8192);
    changed["media"][0]["height"] = json!(8192);
    has_code(&changed, "SEM-025");
    changed = input.clone();
    changed["media"][0]["provenance"]["status"] = json!("synthetic");
    has_code(&changed, "SEM-020");
    changed = input.clone();
    changed["media"][0]["provenance"] = json!({"status":"synthetic","reasons":["future-kind"],"assertedBy":{"kind":"user","name":"test"}});
    assert!(
        validate(&bytes(&changed))
            .unwrap()
            .report
            .issues
            .iter()
            .any(|i| i.code == "SEM-024")
    );
    changed = input.clone();
    changed["files"]
        .as_array_mut()
        .unwrap()
        .push(json!({"path":"Media/other.png","bytes":1,"sha256":"00".repeat(32)}));
    has_code(&changed, "SEM-002");
    changed = input;
    changed["files"][0]["path"] = json!("manifest.json/x");
    has_code(&changed, "SEM-002");
}

#[test]
fn shotlist_manifest_feature_declarations_fail_before_reader_refusals() {
    let mut input = fixture();
    input["requiredFeatures"] = json!(["future.feature"]);
    input["optionalFeatures"] = json!(["future.feature"]);
    has_code(&input, "SEM-022");
    input["requiredFeatures"] = json!([]);
    input["optionalFeatures"] = json!(["overlays"]);
    has_code(&input, "SEM-022");
}

#[test]
fn shotlist_newer_minor_fields_are_ignored_in_their_actual_object_scope() {
    let mut input = fixture();
    still(&mut input);
    input["version"] = json!("1.1");
    // These names are known on other object kinds, but not on a still or scene.
    input["media"][0]["frameRate"] = Value::Null;
    input["media"][0]["frames"] = json!([1]);
    input["media"][0]["duration"] = json!(-1);
    input["media"][0]["licensePath"] = json!("missing");
    input["scenes"][0]["referenceMediaId"] = json!("missing");
    input["scenes"][0]["sceneId"] = json!("missing");
    let accepted = validate(&bytes(&input)).unwrap();
    assert_eq!(accepted.raw, input);
    assert!(accepted.report.accepted);
    input["version"] = json!("1.0");
    has_code(&input, "SCH-001");
}
