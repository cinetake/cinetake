//! Generated native HTML artifacts for explicit offline training-player acceptance.
use std::{fs, io::Read, sync::atomic::AtomicBool};

use ct_app::{export_presets::ExportOptions, html_export};
use ct_engine::captions::CaptionExport;
use ct_i18n::Language;
use ct_model::{
    Clip, ClipSource, FrameRate, Project, Time,
    training::{Hotspot, Question, Training},
};

#[test]
#[ignore = "Generates owned native EN/DE/RU packages for explicit training browser acceptance"]
fn generate_training_browser_fixtures() {
    let target = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    let directory = tempfile::Builder::new()
        .prefix("training-generated-")
        .tempdir_in(target)
        .unwrap();
    let mut project = Project::default();
    project.settings.canvas = [64, 48];
    project.settings.frame_rate = FrameRate::new(10, 1);
    project
        .timeline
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
    project
        .timeline
        .add_marker(Time::from_seconds(1.0), "Beginning");
    project
        .timeline
        .add_marker(Time::from_seconds(5.0), "Later & <literal>");
    project.timeline.captions.add(
        Time::from_seconds(2.0),
        Time::from_seconds(3.0),
        "Caption <literal>".into(),
    );
    project.training = Training {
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
                prompt: "Two </script> plain\nSecond line".into(),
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
    let source = directory.path().join("generated.ctproj");
    project.save(&source).unwrap();
    let source_bytes = fs::read(&source).unwrap();
    let loaded = Project::load(&source).unwrap();
    assert_eq!(loaded.training, project.training);
    assert_eq!(loaded.required_version(), 20);
    let mut options = ExportOptions {
        hardware: false,
        range: Some((Time::from_seconds(1.0), Time::from_seconds(7.0))),
        captions: CaptionExport::Soft,
        ..Default::default()
    };
    options.customize();
    options.custom.audio = None;
    options.exact_size = Some([64, 48]);
    let mut terminal = loaded.clone();
    terminal.training.questions[1].time = Time::from_seconds(7.0) - Time(1);

    for (language, code, exported) in [
        (Language::English, "en", &loaded),
        (Language::German, "de", &loaded),
        (Language::Russian, "ru", &loaded),
        (Language::English, "en-terminal", &terminal),
    ] {
        let child = directory.path().join(code);
        fs::create_dir(&child).unwrap();
        let zip = child.join("training.zip");
        let job = html_export::build_job(
            exported,
            &options,
            zip.clone(),
            "Training <local>",
            language,
        )
        .unwrap();
        html_export::export_new_file(exported, &job, &AtomicBool::new(false), |_| {}).unwrap();
        let mut archive = zip::ZipArchive::new(fs::File::open(zip).unwrap()).unwrap();
        assert_eq!(archive.len(), 6);
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).unwrap();
            let name = entry.name().unwrap().into_owned();
            assert!(matches!(
                name.as_str(),
                "index.html"
                    | "player.js"
                    | "player.css"
                    | "training.js"
                    | "training.css"
                    | "video.mp4"
            ));
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            fs::write(child.join(&name), bytes).unwrap();
        }
        let info = ct_media::probe(&child.join("video.mp4")).unwrap();
        assert_eq!(info.video.len(), 1);
        assert_eq!([info.video[0].width, info.video[0].height], [64, 48]);
        let second_time =
            (exported.training.questions[1].time - Time::from_seconds(1.0)).as_seconds();
        fs::write(child.join(".training-fixture.json"), serde_json::to_vec_pretty(&serde_json::json!({
            "fixture":"generated-training-v3", "language":if code == "en-terminal" { "en" } else { code }, "duration":6,
            "questions":[{"id":"1","time":1,"prompt":project.training.questions[0].prompt,"correct":1},
                         {"id":"2","time":second_time,"prompt":project.training.questions[1].prompt,"correct":0}],
            "hotspot":{"id":"3","start":0,"end":4,"target":5,"rect":[0.25,0.2,0.3,0.25]},
            "threshold":75
        })).unwrap()).unwrap();
    }
    assert_eq!(fs::read(source).unwrap(), source_bytes);
    println!("TRAINING_BROWSER_FIXTURES={}", directory.keep().display());
}

#[test]
#[ignore = "Generates owned native quiz-type packages for tools/training_acceptance/quiz_types.mjs"]
fn generate_quiz_type_browser_fixtures() {
    use ct_model::training::QuestionKind;
    let target = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    let directory = tempfile::Builder::new()
        .prefix("quiz-types-generated-")
        .tempdir_in(target)
        .unwrap();
    let mut project = Project::default();
    project.settings.canvas = [64, 48];
    project.settings.frame_rate = FrameRate::new(10, 1);
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(6.0),
                ClipSource::Color([24, 64, 112, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let question = |id: u64, seconds: f64, choices: &[&str]| Question {
        id,
        time: Time::from_seconds(seconds),
        prompt: format!("Question {id} <literal>"),
        choices: choices.iter().map(|choice| (*choice).to_owned()).collect(),
        correct: 1,
        correct_feedback: format!("Right {id}"),
        incorrect_feedback: format!("Wrong {id}"),
        kind: QuestionKind::SingleChoice,
        correct_choices: Vec::new(),
        weight: 1,
    };
    let mut multiple = question(2, 2.0, &["Red <b>", "Green & co", "Blue"]);
    multiple.kind = QuestionKind::MultipleAnswers;
    multiple.correct = 0;
    multiple.correct_choices = vec![0, 2];
    multiple.weight = 3;
    let mut true_false = question(3, 3.0, &["Stored true", "Stored false"]);
    true_false.kind = QuestionKind::TrueFalse;
    true_false.weight = 2;
    project.training = Training {
        pass_percent: 50,
        questions: vec![
            question(1, 1.0, &["Wrong <one>", "Right & one"]),
            multiple,
            true_false,
        ],
        hotspots: Vec::new(),
    };
    let source = directory.path().join("generated.ctproj");
    project.save(&source).unwrap();
    let source_bytes = fs::read(&source).unwrap();
    let loaded = Project::load(&source).unwrap();
    assert_eq!(loaded.training, project.training);
    assert_eq!(loaded.required_version(), 49);
    let mut options = ExportOptions {
        hardware: false,
        ..Default::default()
    };
    options.customize();
    options.custom.audio = None;
    options.exact_size = Some([64, 48]);
    for (language, code, scorm) in [
        (Language::English, "en", false),
        (Language::German, "de", false),
        (Language::Russian, "ru", false),
        (Language::English, "scorm-en", true),
    ] {
        let child = directory.path().join(code);
        fs::create_dir(&child).unwrap();
        let zip = child.join("quiz.zip");
        let job = if scorm {
            html_export::build_scorm12_job(&loaded, &options, zip.clone(), "Quiz <local>", language)
        } else {
            html_export::build_job(&loaded, &options, zip.clone(), "Quiz <local>", language)
        }
        .unwrap();
        html_export::export_new_file(&loaded, &job, &AtomicBool::new(false), |_| {}).unwrap();
        let mut archive = zip::ZipArchive::new(fs::File::open(zip).unwrap()).unwrap();
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).unwrap();
            let name = entry.name().unwrap().into_owned();
            assert!(!name.contains('/') && !name.contains('\\'));
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            fs::write(child.join(&name), bytes).unwrap();
        }
        let tr = ct_i18n::Translator::new(language);
        let label = |key: &str| tr.format(key, None);
        fs::write(
            child.join(".quiz-fixture.json"),
            serde_json::to_vec_pretty(&serde_json::json!({
                "fixture": "generated-quiz-types-v1", "language": language.code(), "duration": 6,
                "labels": {
                    "true": label("html-player-true"), "false": label("html-player-false"),
                    "selectAll": label("html-player-select-all"),
                    "select": label("html-player-select-answer"),
                    "correct": label("html-player-correct"),
                    "incorrect": label("html-player-incorrect")
                }
            }))
            .unwrap(),
        )
        .unwrap();
    }
    assert_eq!(fs::read(source).unwrap(), source_bytes);
    println!("QUIZ_TYPE_BROWSER_FIXTURES={}", directory.keep().display());
}
