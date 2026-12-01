use super::super::fixtures::{self, Verdict};
use super::{Review, TransitionKind, validate};
use crate::scene_package::reader::report::{Report, Severity};
use serde_json::{Value, json};

const FLICKS: i64 = 705_600_000;
const FRAME: i64 = FLICKS / 30;

fn example() -> Value {
    fixtures::json("examples/manifests/valid/project-cut.json")
}
fn decide(manifest: &Value) -> Verdict {
    let bytes = serde_json::to_vec(manifest).unwrap();
    match validate(&bytes) {
        Ok(admitted) => Verdict::of(&admitted.report),
        Err(report) => Verdict::of(&report),
    }
}
fn refusal(manifest: &Value) -> Report {
    validate(&serde_json::to_vec(manifest).unwrap()).expect_err("the profile refuses this")
}
fn codes(list: &[&str]) -> std::collections::BTreeSet<String> {
    list.iter().map(|code| (*code).to_owned()).collect()
}

/// A1-R1: the example is accepted; the report names the three approximations and
/// the three losses, and says which checks were not performed.
#[test]
fn project_cut_example_is_admitted_with_its_typed_model() {
    let admitted = validate(&fixtures::bytes(
        "examples/manifests/valid/project-cut.json",
    ))
    .unwrap_or_else(|report| panic!("{report:#?}"));
    let report = &admitted.report;
    assert!(report.valid && report.accepted);
    assert_eq!(Verdict::of(report).warnings, codes(&["PRF-011", "RDR-002"]));
    let lost: Vec<_> = report
        .issues
        .iter()
        .filter(|issue| issue.code == "PRF-011")
        .map(|issue| issue.pointer.as_str())
        .collect();
    assert_eq!(
        lost,
        [
            "/timeline/captionTracks/0",
            "/timeline/scenes",
            "/timeline/shots"
        ]
    );
    assert!(!report.issues.iter().any(|issue| issue.code == "PRF-012"));
    // Media-level checks are not part of this admission, and the report says so.
    assert!(report.issues.iter().any(|issue| issue.code == "PRF-010"));
    assert!(
        report
            .not_performed
            .iter()
            .any(|check| check.contains("MED-001"))
    );
    let approximated: Vec<_> = admitted
        .approximations
        .iter()
        .map(|approximation| approximation.feature.as_str())
        .collect();
    assert_eq!(
        approximated,
        [
            "transitions.dissolve",
            "captionStyles.wordEmphasis",
            "loudness"
        ]
    );

    assert_eq!(admitted.package_id, "pkg_project_cut");
    assert_eq!(
        (admitted.project_ref.as_str(), admitted.revision.as_str()),
        ("prj_cut", "1")
    );
    assert_eq!(admitted.duration.ticks(), 6 * FLICKS);
    assert_eq!((admitted.canvas.width, admitted.canvas.height), (160, 90));
    assert_eq!(
        (
            admitted.canvas.frame_rate.num,
            admitted.canvas.frame_rate.den
        ),
        (30, 1)
    );
    assert_eq!(admitted.disclosure.deepfake, Review::Unreviewed);
    assert_eq!(admitted.media.len(), 7);
    assert_eq!(admitted.files.len(), 7);
    assert_eq!(admitted.picture.items.len(), 3);
    assert_eq!(admitted.picture.items[1].source_in.ticks(), FLICKS / 2);
    assert_eq!(
        admitted.picture.transitions[0].kind,
        TransitionKind::HardCut {
            declared: "crossfade".into()
        }
    );
    assert_eq!(
        admitted.picture.transitions[1].kind,
        TransitionKind::FadeThroughBlack {
            half: ct_model::Time::from_ticks(10 * FRAME)
        }
    );
    assert_eq!(admitted.sound.len(), 3);
    assert_eq!(admitted.sound[2].items[0].gain_db, -6.0);
    let captions = admitted.captions.as_ref().unwrap();
    assert_eq!((captions.cues.len(), captions.cues_with_words), (3, 3));
    assert_eq!(captions.cues[1].text, "Größe prüfen.");
    assert_eq!(admitted.chapters[1].start.ticks(), 2 * FLICKS);
    assert_eq!(admitted.scenes, ["scn_1", "scn_2", "scn_3"]);
    assert_eq!(admitted.raw, example());
}

/// Every manifest example of the format repository that is a project, or fails
/// before its kind is known, gets the reference validator's verdict under the
/// profile, with the same error codes.
#[test]
fn project_manifest_examples_get_the_reference_verdict() {
    let mut checked = 0;
    for example in fixtures::examples() {
        if !example.file.ends_with(".json") {
            continue;
        }
        let bytes = fixtures::bytes(&format!("examples/{}", example.file));
        let ours = match validate(&bytes) {
            Ok(admitted) => Verdict::of(&admitted.report),
            Err(report) => Verdict::of(&report),
        };
        let file = &example.file;
        match example.kind.as_deref() {
            Some("project") => {
                assert_eq!(ours.state(), example.verdict.state(), "{file}");
                assert_eq!(ours.errors, example.verdict.errors, "{file}");
                assert_eq!(ours.warnings, example.verdict.warnings, "{file}");
            }
            // Another kind is refused without being certified (PRF-001).
            Some(_) => {
                assert!(
                    !ours.accepted && ours.errors == codes(&["PRF-001"]),
                    "{file}: {ours:?}"
                );
                assert!(!example.verdict.accepted && example.verdict.errors.contains("PRF-001"));
            }
            // The JSON or the schema failed. The reference checks the schema of
            // every kind; the reader checks the members all kinds share and
            // refuses the other kinds, so only the verdict is compared for those.
            None => {
                assert_eq!(ours.state(), "invalid", "{file}: {ours:?}");
                assert_eq!(example.verdict.state(), "invalid", "{file}");
                if ours.errors != codes(&["PRF-001"]) {
                    assert_eq!(ours.errors, example.verdict.errors, "{file}");
                }
            }
        }
        checked += 1;
    }
    assert!(checked >= 60, "{checked} manifest examples");
}

/// The examples the acceptance data name, by their recorded outcome.
#[test]
fn project_cut_refused_examples_are_valid_and_refused_for_one_member() {
    let expected = fixtures::json("examples/expected.json");
    let cases: [(&str, &[&str]); 7] = [
        ("unequal-fade", &["/timeline/tracks/0/transitions/1"]),
        ("picture-opacity", &["/timeline/tracks/0/items/0/opacity"]),
        (
            "caption-width",
            &["/timeline/captionTracks/0/style/maxWidthFraction"],
        ),
        ("markers", &["/timeline/markers"]),
        ("sample-rate", &["/canvas/sampleRate"]),
        // Both clips of the fade: doubled, it fits into neither (0.4.10).
        (
            "fade-fit",
            &["/timeline/tracks/0/items/1", "/timeline/tracks/0/items/2"],
        ),
        ("short-sound", &["/timeline/tracks/3/items/0/duration"]),
    ];
    for (name, pointers) in cases {
        let file = format!("manifests/valid/project-cut-refused-{name}.json");
        assert_eq!(
            expected[&file]["profiles"]["project-cut-1"], false,
            "{file}"
        );
        let report = validate(&fixtures::bytes(&format!("examples/{file}"))).unwrap_err();
        assert!(report.valid && !report.accepted, "{file}");
        let refusals: Vec<_> = report
            .issues
            .iter()
            .filter(|issue| issue.severity == Severity::Refusal)
            .map(|issue| (issue.code.as_str(), issue.pointer.as_str()))
            .collect();
        let expected: Vec<_> = pointers
            .iter()
            .map(|pointer| ("PRF-002", *pointer))
            .collect();
        assert_eq!(refusals, expected, "{file}");
        assert_eq!(
            Verdict::of(&report).warnings,
            codes(&["PRF-011", "RDR-002"]),
            "{file}"
        );
    }
    let accepted = &expected["manifests/valid/project-cut.json"]["profiles"]["project-cut-1"];
    assert_eq!(*accepted, true);
}

/// A1-R2: a required feature refuses the package, and the package stays valid.
#[test]
fn project_required_feature_refuses_a_valid_package() {
    let mut manifest = example();
    manifest["requiredFeatures"] = json!(["transitions.dissolve"]);
    manifest["optionalFeatures"] = json!(["captionStyles.wordEmphasis", "loudness"]);
    let report = refusal(&manifest);
    assert!(report.valid && !report.accepted);
    assert_eq!(Verdict::of(&report).errors, codes(&["RDR-001"]));
    assert!(report.issues.iter().any(|issue| {
        issue.code == "RDR-001" && issue.message.contains("transitions.dissolve")
    }));
    // Nothing was admitted, so nothing claims that media checks were left out.
    assert!(report.not_performed.is_empty());
}

/// A1-R3: what the profile cannot show exactly is refused at the pointer the
/// reference names, never dropped.
#[test]
fn project_profile_refuses_at_the_reference_pointers() {
    type Change = fn(&mut Value);
    let cases: [(Change, &str); 17] = [
        // Doubled, the fades through black of s2 (outgoing) and s3 (incoming) no
        // longer fit; in the core they do.
        (
            |m| {
                for half in ["outDuration", "inDuration"] {
                    m["timeline"]["tracks"][0]["transitions"][1][half] = json!(35 * FRAME);
                }
            },
            "/timeline/tracks/0/items/1",
        ),
        (
            |m| {
                for half in ["outDuration", "inDuration"] {
                    m["timeline"]["tracks"][0]["transitions"][1][half] = json!(35 * FRAME);
                }
            },
            "/timeline/tracks/0/items/2",
        ),
        (
            |m| m["timeline"]["tracks"][3]["items"][0]["duration"] = json!(FLICKS / 2000),
            "/timeline/tracks/3/items/0/duration",
        ),
        (
            |m| m["timeline"]["tracks"][0]["transitions"][1]["inDuration"] = json!(5 * FRAME),
            "/timeline/tracks/0/transitions/1",
        ),
        (
            |m| m["timeline"]["tracks"][0]["items"][0]["opacity"] = json!(0.5),
            "/timeline/tracks/0/items/0/opacity",
        ),
        (
            |m| {
                m["timeline"]["tracks"][0]["items"][0]["sourceRect"] =
                    json!({"x":0,"y":0,"w":160,"h":90})
            },
            "/timeline/tracks/0/items/0/sourceRect",
        ),
        (
            |m| m["timeline"]["tracks"][0]["items"][2]["playback"] = json!({}),
            "/timeline/tracks/0/items/2/playback",
        ),
        (
            |m| m["timeline"]["captionTracks"][0]["style"]["maxWidthFraction"] = json!(0.8),
            "/timeline/captionTracks/0/style/maxWidthFraction",
        ),
        (
            |m| m["timeline"]["markers"] = json!([{"id":"mrk_1","time":FLICKS,"label":"Schnitt"}]),
            "/timeline/markers",
        ),
        (
            |m| m["canvas"]["sampleRate"] = json!(44100),
            "/canvas/sampleRate",
        ),
        // A clip that is not the canvas's size would need a fit the reader does not compute.
        (
            |m| {
                m["canvas"]["width"] = json!(320);
                m["canvas"]["height"] = json!(180);
            },
            "/timeline/tracks/0/items/0/mediaId",
        ),
        (
            |m| m["media"][1]["frameRate"] = json!({"num":25,"den":1}),
            "/timeline/tracks/0/items/1/mediaId",
        ),
        (
            |m| {
                m["transcripts"] =
                    json!([{"id":"t","mediaId":"aud_n1","audioStream":0,"language":"de","cues":[]}])
            },
            "/transcripts",
        ),
        (
            |m| {
                m["timeline"]["tracks"][2]["language"] = json!("en-US");
                m["optionalFeatures"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!("multiLanguage"));
            },
            "/timeline/tracks",
        ),
        (
            |m| {
                m["optionalFeatures"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!("multiLanguage"));
                let second = m["timeline"]["captionTracks"][0].clone();
                m["timeline"]["captionTracks"]
                    .as_array_mut()
                    .unwrap()
                    .push(second);
                m["timeline"]["captionTracks"][1]["id"] = json!("cap_en");
                m["timeline"]["captionTracks"][1]["language"] = json!("en-US");
            },
            "/timeline/captionTracks",
        ),
        (
            |m| {
                m["media"][6]["kind"] = json!("image");
                let image = m["media"][6].as_object_mut().unwrap();
                for member in ["duration", "sampleRate", "channels"] {
                    image.remove(member);
                }
                image.extend(
                    json!({"width":16,"height":16,"hasAlpha":false})
                        .as_object()
                        .unwrap()
                        .clone(),
                );
                m["timeline"]["tracks"].as_array_mut().unwrap().pop();
            },
            "/media/6",
        ),
        (
            |m| {
                m["timeline"]["tracks"][3]["items"][0]["mediaId"] = json!("vid_scene_3");
                m["timeline"]["tracks"][3]["items"][0]["audioStream"] = json!(0);
                m["media"][2]["audioStreams"] = json!([{"sampleRate":48000,"channels":2}]);
            },
            "/timeline/tracks/3/items/0/mediaId",
        ),
    ];
    for (change, pointer) in cases {
        let mut manifest = example();
        change(&mut manifest);
        let report = refusal(&manifest);
        assert!(report.valid && !report.accepted, "{pointer}: {report:#?}");
        let refused: Vec<_> = report
            .issues
            .iter()
            .filter(|issue| issue.code == "PRF-002")
            .map(|issue| issue.pointer.as_str())
            .collect();
        assert!(refused.contains(&pointer), "{pointer}: {refused:?}");
    }
}

/// 0.4.10: fades that fit exactly are accepted, as is an item of exactly 1 ms; time
/// after the last item is reported once, with its length in flicks.
#[test]
fn project_profile_accepts_at_the_limits_and_reports_the_tail() {
    let mut fits = example();
    for half in ["outDuration", "inDuration"] {
        // 30 frames each way, doubled, is the whole two seconds of s3.
        fits["timeline"]["tracks"][0]["transitions"][1][half] = json!(30 * FRAME);
    }
    assert_eq!(decide(&fits).state(), "accepted");
    let mut shortest = example();
    shortest["timeline"]["tracks"][3]["items"][0]["duration"] = json!(FLICKS / 1000);
    assert_eq!(decide(&shortest).state(), "accepted");

    let tail = |manifest: &Value| -> Vec<String> {
        let admitted = validate(&serde_json::to_vec(manifest).unwrap()).unwrap();
        let found = admitted
            .report
            .issues
            .iter()
            .filter(|issue| issue.code == "PRF-011" && issue.pointer == "/timeline/duration");
        found.map(|issue| issue.message.clone()).collect()
    };
    assert!(tail(&example()).is_empty());
    let mut longer = example();
    let duration = longer["timeline"]["duration"].as_i64().unwrap();
    longer["timeline"]["duration"] = json!(duration + FLICKS);
    let said = tail(&longer);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].contains("the time after the last item (705600000 flicks) is not kept"),
        "{said:?}"
    );
}

#[test]
fn project_reader_refuses_other_kinds_without_certifying_them() {
    for kind in ["shotlist", "takes", "recording"] {
        let report = validate(&fixtures::bytes(&format!(
            "examples/manifests/valid/{kind}.json"
        )))
        .unwrap_err();
        assert!(!report.accepted, "{kind}");
        assert_eq!(Verdict::of(&report).errors, codes(&["PRF-001"]), "{kind}");
        assert!(
            report
                .not_performed
                .iter()
                .any(|check| check.contains(kind)),
            "{kind}"
        );
    }
    // The members every kind shares are still checked first.
    let mut shotlist = fixtures::json("examples/manifests/valid/shotlist.json");
    shotlist["id"] = json!("not an id");
    assert_eq!(decide(&shotlist).errors, codes(&["SCH-001"]));
}

/// The differential corpus: at least 80 mutated variants of the example, each with
/// the verdict of the reference validator under `--profile project-cut-1`. The
/// reader accepts exactly the manifests the reference accepts, and reports the same
/// error and warning codes, inside the profile's subset and outside it.
///
/// A case with a `divergence` is one where the reader deliberately decides
/// otherwise. It must decide as the corpus says, and the reference must still
/// decide differently, so a corrected reference brings the case back here.
#[test]
fn project_corpus_is_decided_like_the_reference_validator() {
    let (corpus, recorded) = fixtures::corpus();
    assert!(corpus.cases.len() >= 80, "{} cases", corpus.cases.len());
    let mut failures = Vec::new();
    let (mut inside, mut divergences) = (0, 0);
    for case in &corpus.cases {
        let ours = match validate(&corpus.manifest(case)) {
            Ok(admitted) => Verdict::of(&admitted.report),
            Err(report) => Verdict::of(&report),
        };
        let reference = case.reference();
        let expected = match &case.divergence {
            Some(divergence) => {
                divergences += 1;
                assert!(!divergence.why.is_empty());
                if reference.as_ref() == Some(&divergence.reader) {
                    failures.push(format!("{}: the reference no longer differs", case.name));
                }
                divergence.reader.clone()
            }
            None => reference.unwrap_or_else(|| panic!("{}: no reference verdict", case.name)),
        };
        if ours != expected {
            failures.push(format!(
                "{}:\n  reader   {ours:?}\n  expected {expected:?}",
                case.name
            ));
        }
        inside += usize::from(!case.outside);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    if recorded {
        assert!(inside >= 80, "{inside} cases inside the subset");
        assert_eq!(
            divergences, 1,
            "every divergence is named in the README of testdata"
        );
    }
}

/// SEM-007: sums near the end of the Time range are computed without overflow.
#[test]
fn project_times_at_the_end_of_the_time_range_do_not_overflow() {
    const MAX: i64 = (1 << 53) - 1;
    let mut manifest = example();
    manifest["timeline"]["duration"] = json!(MAX);
    for track in 1..4 {
        for item in manifest["timeline"]["tracks"][track]["items"]
            .as_array_mut()
            .unwrap()
        {
            item["start"] = json!(MAX);
            item["duration"] = json!(MAX);
            item["sourceIn"] = json!(MAX);
            item["fadeIn"] = json!(MAX);
            item["fadeOut"] = json!(MAX);
        }
    }
    for item in manifest["timeline"]["tracks"][0]["items"]
        .as_array_mut()
        .unwrap()
    {
        item["start"] = json!(MAX);
        item["duration"] = json!(MAX);
        item["sourceIn"] = json!(MAX);
    }
    for transition in manifest["timeline"]["tracks"][0]["transitions"]
        .as_array_mut()
        .unwrap()
    {
        for member in ["duration", "outDuration", "inDuration"] {
            if transition.get(member).is_some() {
                transition[member] = json!(MAX);
            }
        }
    }
    for medium in manifest["media"].as_array_mut().unwrap() {
        medium["duration"] = json!(MAX);
        medium["provenance"] = json!({
            "status":"synthetic","reasons":["ai-voice"],"assertedBy":{"kind":"user","name":"x"},
            "segments":[{"stream":0,"start":MAX,"duration":MAX,"reasons":["ai-voice"]}]
        });
    }
    for cue in manifest["timeline"]["captionTracks"][0]["cues"]
        .as_array_mut()
        .unwrap()
    {
        cue["start"] = json!(MAX);
        cue["end"] = json!(MAX);
    }
    for scene in manifest["timeline"]["scenes"].as_array_mut().unwrap() {
        scene["start"] = json!(MAX);
        scene["duration"] = json!(MAX);
    }
    let verdict = decide(&manifest);
    assert!(!verdict.valid);
    for code in ["SEM-007", "SEM-025", "SEM-020", "SEM-016", "SEM-018"] {
        assert!(verdict.errors.contains(code), "{code}: {verdict:?}");
    }
}
