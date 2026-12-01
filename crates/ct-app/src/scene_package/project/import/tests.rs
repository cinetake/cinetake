use super::super::fixtures::{self, same_json};
use super::super::manifest::validate;
use super::{CutKind, LineKind, linear_gain, marking, plan};
use ct_model::Time;
use serde_json::json;

const FLICKS: i64 = 705_600_000;

fn example() -> super::Manifest {
    validate(&fixtures::bytes(
        "examples/manifests/valid/project-cut.json",
    ))
    .unwrap()
}

/// A1-R5: the import of the example is the reference import the format repository
/// keeps as a literal copy, with the same member names and the same numbers.
#[test]
fn project_cut_import_plan_equals_the_reference_import() {
    let contract = fixtures::json("examples/contract/a1-import.json");
    assert_eq!(contract["manifest"], "manifests/valid/project-cut.json");
    assert_eq!(contract["profile"], "project-cut-1");
    let result = plan(&example());
    let ours = serde_json::to_value(&result).unwrap();
    assert!(
        same_json(&ours, &contract["import"]),
        "{}",
        serde_json::to_string_pretty(&ours).unwrap()
    );
    // Spot checks that do not depend on the stored copy.
    assert_eq!(result.canvas.background, "#000000");
    let picture: Vec<_> = result
        .picture
        .iter()
        .map(|clip| {
            (
                clip.item_id.as_str(),
                clip.start.ticks(),
                clip.duration.ticks(),
                clip.source_in.ticks(),
            )
        })
        .collect();
    assert_eq!(
        picture,
        [
            ("s1", 0, 2 * FLICKS, 0),
            ("s2", 2 * FLICKS, 2 * FLICKS, FLICKS / 2),
            ("s3", 4 * FLICKS, 2 * FLICKS, 0)
        ]
    );
    // The optional crossfade falls back to a hard cut; the core fade stays, ten
    // frames a side.
    assert_eq!(result.cuts[0].kind, CutKind::Cut);
    assert_eq!(
        result.cuts[1].kind,
        CutKind::FadeThroughBlack {
            half: Time::from_ticks(10 * FLICKS / 30)
        }
    );
    assert_eq!(result.sound[2].clips[0].gain_db, -6.0);
    assert_eq!(result.sound[0].gain_db, 0.0);
    assert!(!result.picture_hidden);
    assert!(
        result
            .captions
            .as_ref()
            .unwrap()
            .cues
            .iter()
            .all(|cue| !cue.text.is_empty())
    );
    let kinds: Vec<_> = result.report.iter().map(|line| line.kind).collect();
    use LineKind::{Approximation, Discarded, Synthetic, Unreviewed};
    assert_eq!(
        kinds,
        [
            Approximation,
            Approximation,
            Approximation,
            Discarded,
            Discarded,
            Discarded,
            Synthetic,
            Synthetic,
            Synthetic,
            Unreviewed,
            Unreviewed
        ]
    );
}

#[test]
fn linear_gain_is_exact_silence_at_minus_96_decibels_and_below() {
    assert_eq!(linear_gain(0.0), 1.0);
    assert_eq!(linear_gain(-96.0), 0.0);
    assert_eq!(linear_gain(-1000.0), 0.0);
    assert!(linear_gain(-95.99) > 0.0);
    assert_eq!(linear_gain(20.0), 10.0);
    assert_eq!(linear_gain(-6.0), 0.501_187_233_627_272_2);
}

/// A1-R6: a marking counts what is evaluated, and only that.
#[test]
fn project_cut_marking_counts_only_what_a_range_evaluates() {
    let manifest = example();
    let mark = |start: i64, end: i64, muted: &[&str]| {
        let marking = marking(
            &manifest,
            Time::from_ticks(start),
            Time::from_ticks(end),
            muted,
        );
        (marking.synthetic, marking.reasons)
    };
    let reasons = |list: &[&str]| {
        list.iter()
            .map(|reason| (*reason).to_owned())
            .collect::<Vec<_>>()
    };
    // The whole timeline as imported: the AI picture of scene 1 and the AI voice of
    // both narrations.
    assert_eq!(
        mark(0, 6 * FLICKS, &[]),
        (true, reasons(&["ai-image", "ai-voice"]))
    );
    // Scene 3 only: nothing synthetic is on screen or heard.
    assert_eq!(mark(4 * FLICKS, 6 * FLICKS, &[]), (false, reasons(&[])));
    // Scene 2 after its narration ended (3.5 s to 4 s): unknown picture, and silence
    // from the voice.
    assert_eq!(mark(7 * FLICKS / 2, 4 * FLICKS, &[]), (false, reasons(&[])));
    // A muted narration track is not counted; the picture still is.
    assert_eq!(
        mark(0, 6 * FLICKS, &["trk_narration"]),
        (true, reasons(&["ai-image"]))
    );
    // The crossfade is a hard cut under this profile, so the pre-roll of scene 2
    // inside scene 1 is never evaluated: scene 2 alone owes no marking for it.
    assert_eq!(
        mark(2 * FLICKS, 7 * FLICKS / 2, &["trk_narration"]),
        (false, reasons(&[]))
    );
    assert_eq!(mark(3 * FLICKS, 3 * FLICKS, &[]), (false, reasons(&[])));
}

#[test]
fn project_marking_follows_provenance_segments_and_silence() {
    let mut raw = fixtures::json("examples/manifests/valid/project-cut.json");
    // The first narration is synthetic in its second half only, and the first clip
    // in its first quarter second only.
    raw["media"][3]["provenance"]["segments"] =
        json!([{"stream":0,"start":FLICKS,"duration":FLICKS,"reasons":["ai-voice"]}]);
    raw["media"][0]["provenance"]["segments"] =
        json!([{"stream":"video","start":0,"duration":FLICKS / 4,"reasons":["ai-image"]}]);
    // The second narration plays at -96 dB: exact silence.
    raw["timeline"]["tracks"][1]["items"][1]["gainDb"] = json!(-96);
    let manifest = validate(&serde_json::to_vec(&raw).unwrap()).unwrap();
    let mark = |start: i64, end: i64| {
        marking(
            &manifest,
            Time::from_ticks(start),
            Time::from_ticks(end),
            &[],
        )
        .reasons
    };
    assert_eq!(mark(0, 6 * FLICKS), ["ai-image", "ai-voice"]);
    assert_eq!(mark(FLICKS / 4, FLICKS), [] as [&str; 0]);
    assert_eq!(mark(FLICKS / 4 - 1, FLICKS), ["ai-image"]);
    assert_eq!(mark(FLICKS / 4, FLICKS + 1), ["ai-voice"]);
    assert_eq!(mark(2 * FLICKS, 6 * FLICKS), [] as [&str; 0]);
    // The plan keeps the segments on the medium.
    let plan = serde_json::to_value(plan(&manifest)).unwrap();
    assert_eq!(plan["media"][3]["provenance"]["segments"][0]["stream"], 0);
    assert_eq!(
        plan["media"][0]["provenance"]["segments"][0]["stream"],
        "video"
    );
}

/// Every manifest of the differential corpus that the reference accepts: the plan
/// is the reference import, member for member and number for number, and four
/// markings are the reference markings.
#[test]
fn project_corpus_imports_like_the_reference() {
    let (corpus, recorded) = fixtures::corpus();
    let (mut imports, mut markings) = (0, 0);
    for case in &corpus.cases {
        // No manifest the reference accepts may stop its reference import.
        assert!(case.import_crashed.is_none(), "{}", case.name);
        let Some(reference) = corpus.import(case) else {
            continue;
        };
        let manifest = match validate(&corpus.manifest(case)) {
            Ok(manifest) => manifest,
            // The reader refuses what the reference accepts only where the corpus
            // says so and why.
            Err(_) if case.divergence.is_some() => continue,
            Err(report) => panic!("{}: {report:#?}", case.name),
        };
        let ours = serde_json::to_value(plan(&manifest)).unwrap();
        assert!(
            same_json(&ours, &reference),
            "{}:\n{}\n{}",
            case.name,
            serde_json::to_string(&ours).unwrap(),
            serde_json::to_string(&reference).unwrap()
        );
        imports += 1;
        for range in &corpus.markings(case) {
            let muted: Vec<&str> = range.muted_tracks.iter().map(String::as_str).collect();
            let ours = marking(
                &manifest,
                Time::from_ticks(range.start),
                Time::from_ticks(range.end),
                &muted,
            );
            assert_eq!(
                serde_json::to_value(&ours).unwrap(),
                range.marking,
                "{}",
                case.name
            );
            markings += 1;
        }
    }
    if recorded {
        assert!(
            imports >= 50 && markings >= 200,
            "{imports} imports, {markings} markings"
        );
    }
}

/// A hidden picture track is imported hidden, with its clips, and is not counted.
#[test]
fn project_hidden_picture_is_imported_hidden_and_owes_no_marking() {
    let mut raw = fixtures::json("examples/manifests/valid/project-cut.json");
    raw["timeline"]["tracks"][0]["hidden"] = json!(true);
    let manifest = validate(&serde_json::to_vec(&raw).unwrap()).unwrap();
    let plan = plan(&manifest);
    assert!(plan.picture_hidden);
    assert_eq!(plan.picture.len(), 3);
    let whole =
        |muted: &[&str]| marking(&manifest, Time::from_ticks(0), manifest.duration, muted).reasons;
    assert_eq!(whole(&[]), ["ai-voice"]);
    assert_eq!(whole(&["trk_narration"]), [] as [&str; 0]);
}

/// Namespaces are those of the manifest's own objects; what an extension holds is
/// its data and is not searched for more of them.
#[test]
fn project_import_report_ignores_extensions_inside_extension_data() {
    let mut raw = fixtures::json("examples/manifests/valid/project-cut.json");
    raw["extensions"] = json!({
        "org.example": {"extensions": {"inner.one": 1}, "list": [{"extensions": {"inner.two": 2}}]}
    });
    raw["timeline"]["tracks"][1]["extensions"] = json!({"aa.track": [{"extensions": {"x.y": 1}}]});
    let manifest = validate(&serde_json::to_vec(&raw).unwrap()).unwrap();
    let ignored: Vec<_> = plan(&manifest)
        .report
        .into_iter()
        .filter(|line| line.kind == LineKind::Ignored)
        .map(|line| line.subject)
        .collect();
    assert_eq!(ignored, ["extensions.aa.track", "extensions.org.example"]);
}

/// Namespaces are read where spec 6.4 allows `extensions`: the root, media, tracks,
/// their items, timeline scenes and shots. A member of that name anywhere else in a
/// later minor version is an unknown member, which admission reports (SCH-002), and
/// no extension namespace.
#[test]
fn project_import_report_reads_extensions_only_where_the_format_has_them() {
    let mut raw = fixtures::json("examples/manifests/valid/project-cut.json");
    raw["version"] = json!("1.1");
    raw["media"][0]["extensions"] = json!({"org.example.medium": {}});
    raw["timeline"]["scenes"][0]["extensions"] = json!({"org.example.scene": {}});
    raw["canvas"]["extensions"] = json!({"org.example.canvas": {}});
    raw["timeline"]["captionTracks"][0]["cues"][0]["extensions"] = json!({"org.example.cue": 1});
    raw["futureMember"] = json!({"extensions": {"org.example.future": {}}});
    let manifest = validate(&serde_json::to_vec(&raw).unwrap()).unwrap();
    let unknown: Vec<_> = manifest
        .report
        .issues
        .iter()
        .filter(|issue| issue.code == "SCH-002")
        .map(|issue| format!("{} {}", issue.pointer, issue.message))
        .collect();
    for member in [
        "/canvas",
        "futureMember",
        "/timeline/captionTracks/0/cues/0",
    ] {
        assert!(
            unknown.iter().any(|issue| issue.contains(member)),
            "{member}: {unknown:?}"
        );
    }
    let ignored: Vec<_> = plan(&manifest)
        .report
        .into_iter()
        .filter(|line| line.kind == LineKind::Ignored)
        .map(|line| line.subject)
        .collect();
    assert_eq!(
        ignored,
        [
            "extensions.org.example.medium",
            "extensions.org.example.scene"
        ]
    );
}

#[test]
fn project_import_report_names_fallbacks_losses_and_ignored_namespaces_in_order() {
    let mut raw = fixtures::json("examples/manifests/valid/project-cut.json");
    raw["optionalFeatures"] = json!(["vendor.zoom", "captionStyles.wordEmphasis", "loudness"]);
    raw["timeline"]["tracks"][0]["transitions"][0]["type"] = json!("zoom");
    raw["timeline"]["loudness"] =
        json!({"integratedLufs":-16,"truePeakDbtp":-1.5,"loudnessRange":11});
    raw["extensions"] = json!({"org.example":1});
    raw["media"][0]["extensions"] = json!({"aa.first":1});
    raw["disclosure"] = json!({
        "deepfake":"no","platformFlags":{"youtubeGenAi":"unreviewed"},
        "reviewedBy":{"name":"A. Person","reviewedAt":"2026-11-05T10:00:00Z"}
    });
    let manifest = validate(&serde_json::to_vec(&raw).unwrap()).unwrap();
    let plan = plan(&manifest);
    let lines: Vec<_> = plan
        .report
        .iter()
        .map(|line| (line.kind, line.subject.as_str(), line.objects.join(" ")))
        .collect();
    use LineKind::{Approximation, Discarded, Ignored, Synthetic, Unreviewed};
    assert_eq!(
        lines,
        [
            // An unknown optional feature has no objects of its own to name.
            (Approximation, "vendor.zoom", String::new()),
            (Approximation, "captionStyles.wordEmphasis", "cap_de".into()),
            (Approximation, "loudness", String::new()),
            (Discarded, "words", "cap_de".into()),
            (Discarded, "scenes", "scn_1 scn_2 scn_3".into()),
            (Discarded, "shots", "sht_1 sht_2 sht_3".into()),
            (Ignored, "extensions.aa.first", String::new()),
            (Ignored, "extensions.org.example", String::new()),
            (Synthetic, "vid_scene_1", "ai-image".into()),
            (Synthetic, "aud_n1", "ai-voice".into()),
            (Synthetic, "aud_n2", "ai-voice".into()),
            (
                Unreviewed,
                "disclosure.platformFlags.youtubeGenAi",
                String::new()
            ),
        ]
    );
    // The unknown transition type is a hard cut, like the crossfade it replaced.
    assert_eq!(plan.cuts[0].kind, CutKind::Cut);
}
