//! Owned native packages for explicit browser/LMS-adapter acceptance.
use std::{fs, io::Read, sync::atomic::AtomicBool};

use ct_app::{export_presets::ExportOptions, html_export};
use ct_engine::captions::CaptionExport;
use ct_i18n::Language;
use ct_model::{
    Clip, ClipSource, FrameRate, Project, Time,
    training::{Hotspot, Question, Training},
};

fn fixture() -> Project {
    let mut p = Project::default();
    p.settings.canvas = [64, 48];
    p.settings.frame_rate = FrameRate::new(10, 1);
    p.timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(8.0),
                ClipSource::Color([24, 64, 112, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    p.timeline.add_marker(Time::from_seconds(1.0), "Beginning");
    p.timeline
        .add_marker(Time::from_seconds(5.0), "Later & <literal>");
    p.timeline.captions.add(
        Time::from_seconds(2.0),
        Time::from_seconds(3.0),
        "Caption <literal>".into(),
    );
    p.training = Training {
        pass_percent: 75,
        questions: vec![
            Question {
                id: 1,
                time: Time::from_seconds(2.0),
                prompt: "One <img src=x onerror=alert(1)> & Ω".into(),
                choices: vec!["Wrong <choice>".into(), "Right & safe".into()],
                correct: 1,
                correct_feedback: "Correct <one>".into(),
                incorrect_feedback: "Incorrect & one".into(),
                kind: ct_model::training::QuestionKind::SingleChoice,
                correct_choices: Vec::new(),
                weight: 1,
            },
            Question {
                id: 2,
                time: Time::from_seconds(4.0),
                prompt: "Two </script> plain".into(),
                choices: vec!["Right two".into(), "Wrong two".into()],
                correct: 0,
                correct_feedback: "Correct two".into(),
                incorrect_feedback: "Incorrect two".into(),
                kind: ct_model::training::QuestionKind::SingleChoice,
                correct_choices: Vec::new(),
                weight: 1,
            },
        ],
        hotspots: vec![Hotspot {
            id: 3,
            label: "Jump <literal>".into(),
            start: Time::from_seconds(1.0),
            end: Time::from_seconds(5.0),
            target: Time::from_seconds(6.0),
            rect: [0.25, 0.2, 0.3, 0.25],
        }],
    };
    p
}

#[test]
#[ignore = "Generates owned native SCORM packages for explicit browser acceptance"]
fn generate_scorm_browser_fixtures() {
    let target = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    let directory = tempfile::Builder::new()
        .prefix("scorm-generated-")
        .tempdir_in(target)
        .unwrap();
    let p = fixture();
    let source = directory.path().join("generated.ctproj");
    p.save(&source).unwrap();
    let original = fs::read(&source).unwrap();
    let mut options = ExportOptions {
        hardware: false,
        range: Some((Time::from_seconds(1.0), Time::from_seconds(7.0))),
        captions: CaptionExport::Soft,
        ..Default::default()
    };
    options.customize();
    options.custom.audio = None;
    options.exact_size = Some([64, 48]);
    for (code, lang, count) in [
        ("en", Language::English, 2),
        ("de", Language::German, 2),
        ("ru", Language::Russian, 2),
        ("empty", Language::English, 0),
        ("many", Language::English, 256),
        ("pending", Language::English, 2),
    ] {
        let mut project = p.clone();
        if count == 0 {
            project.training = Training::default();
        }
        if count == 256 {
            project.training.hotspots.clear();
            project.training.questions = (1..=256)
                .map(|id| Question {
                    id,
                    time: Time::from_seconds(2.0),
                    prompt: format!("Question {id}"),
                    choices: (0..8).map(|n| format!("Choice {n}")).collect(),
                    correct: 7,
                    correct_feedback: String::new(),
                    incorrect_feedback: String::new(),
                    kind: ct_model::training::QuestionKind::SingleChoice,
                    correct_choices: Vec::new(),
                    weight: 1,
                })
                .collect();
        }
        if code == "pending" {
            // Both questions enter one native playback interval after the export start.
            project.training.hotspots.clear();
            for question in &mut project.training.questions {
                question.time = Time::from_seconds(1.01);
            }
        }
        let folder = directory.path().join(code);
        fs::create_dir(&folder).unwrap();
        if code == "pending" {
            project.save(&folder.join("generated.ctproj")).unwrap();
        }
        let destination = folder.join("scorm.zip");
        let job = html_export::build_scorm12_job(
            &project,
            &options,
            destination.clone(),
            "Training <local> & Ω",
            lang,
        )
        .unwrap();
        html_export::export_new_file(&project, &job, &AtomicBool::new(false), |_| {}).unwrap();
        let archive_bytes = fs::read(&destination).unwrap();
        let mut archive = zip::ZipArchive::new(fs::File::open(&destination).unwrap()).unwrap();
        let mut names = Vec::new();
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).unwrap();
            let name = entry.name().unwrap().into_owned();
            assert!(!name.contains('/') && !name.contains('\\'));
            assert!(!names.contains(&name));
            names.push(name.clone());
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            fs::write(folder.join(name), bytes).unwrap();
        }
        for required in [
            "index.html",
            "imsmanifest.xml",
            "player.js",
            "player.css",
            "training.js",
            "training.css",
            "scorm12.js",
            "scorm-bootstrap.js",
            "video.mp4",
        ] {
            assert!(names.iter().any(|n| n == required), "{required}");
        }
        let info = ct_media::probe(&folder.join("video.mp4")).unwrap();
        assert_eq!([info.video[0].width, info.video[0].height], [64, 48]);
        assert!(
            html_export::export_new_file(&project, &job, &AtomicBool::new(false), |_| {}).is_err()
        );
        assert_eq!(fs::read(&destination).unwrap(), archive_bytes);
        fs::write(folder.join(".scorm-fixture.json"),serde_json::to_vec_pretty(&serde_json::json!({"fixture":"generated-scorm-v1","language":lang.code(),"duration":6,"questions":count,"threshold":project.training.pass_percent,"source_range_ticks":[Time::from_seconds(1.0).ticks(),Time::from_seconds(7.0).ticks()]})).unwrap()).unwrap();
    }
    assert_eq!(fs::read(&source).unwrap(), original);
    println!("SCORM_BROWSER_FIXTURES={}", directory.keep().display());
}
