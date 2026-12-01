use super::*;
use crate::html_export::training as export_training;
use ct_model::{
    Clip, ClipSource, Time,
    training::{Hotspot, Question, QuestionKind},
};

fn project() -> Project {
    let mut project = Project::default();
    project.settings.canvas = [64, 48];
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(8.0),
                ClipSource::Color([1, 2, 3, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project.training.questions = vec![
        question(1, 1.0, "First </template><script>bad()</script> & α"),
        question(2, 3.0, "Second"),
        question(4, 7.0, "Outside range"),
    ];
    project.training.hotspots = vec![Hotspot {
        id: 3,
        label: "Go <there> & now".into(),
        start: Time::ZERO,
        end: Time::from_seconds(4.0),
        target: Time::from_seconds(5.0),
        rect: [0.25, 0.2, 0.3, 0.25],
    }];
    project.training.pass_percent = 75;
    project
}

fn question(id: u64, at: f64, prompt: &str) -> Question {
    Question {
        id,
        time: Time::from_seconds(at),
        prompt: prompt.into(),
        choices: vec!["Wrong <b>".into(), "Right & good".into()],
        correct: 1,
        correct_feedback: "Good </p>".into(),
        incorrect_feedback: "Try later".into(),
        kind: ct_model::training::QuestionKind::SingleChoice,
        correct_choices: Vec::new(),
        weight: 1,
    }
}

fn job(project: &Project, directory: &std::path::Path) -> HtmlJob {
    let mut options = fixture::options();
    options.range = Some((Time::from_seconds(1.0), Time::from_seconds(7.0)));
    build_job(
        project,
        &options,
        directory.join("delivery.zip"),
        "Training",
        Language::English,
    )
    .unwrap()
}

#[test]
fn edge_aligned_hotspot_survives_project_reopen_and_html_admission_exactly() {
    let directory = tempfile::tempdir().unwrap();
    let mut project = project();
    project.training.hotspots[0].rect = [0.8, 0.8, 0.2, 0.2];
    let path = directory.path().join("edge-hotspot.ctproj");
    project.save(&path).unwrap();
    let bytes = fs::read(&path).unwrap();
    let loaded = Project::load(&path).unwrap();
    assert_eq!(loaded, project);
    let job = job(&loaded, directory.path());
    let documents = document::build(&loaded, &job).unwrap();
    assert!(
        documents
            .html
            .contains("data-x=\"0.8\" data-y=\"0.8\" data-width=\"0.2\" data-height=\"0.2\"")
    );
    assert_eq!(loaded.training.hotspots[0].rect, [0.8, 0.8, 0.2, 0.2]);
    assert_eq!(fs::read(path).unwrap(), bytes);
}

#[test]
fn training_range_is_root_clock_bounded_and_text_is_inert() {
    let dir = tempfile::tempdir().unwrap();
    let project = project();
    let before = project.clone();
    let job = job(&project, dir.path());
    let documents = document::build(&project, &job).unwrap();
    assert!(documents.training);
    let html = &documents.html;
    assert!(html.contains("data-question-id=\"1\" data-question-time=\"0\""));
    assert!(html.contains("data-question-id=\"2\" data-question-time=\"2\""));
    assert!(!html.contains("Outside range"));
    assert!(
        html.contains("data-hotspot-start=\"0\" data-hotspot-end=\"3\" data-hotspot-target=\"4\"")
    );
    assert!(html.contains("data-pass-percent=\"75\""));
    assert!(html.contains("First &lt;/template&gt;&lt;script&gt;bad()&lt;/script&gt; &amp; α"));
    assert!(!html.contains("<script>bad()"));
    assert_eq!(html.matches("<script ").count(), 2);
    assert!(html.contains("controlsList=\"nofullscreen\""));
    assert!(html.contains("data-open-question=\"1\""));
    assert!(html.contains("id=\"training-status\""));
    assert_eq!(project, before);
}

#[test]
fn training_export_refuses_stale_global_metadata_and_outside_navigation_targets() {
    let mut project = project();
    let range = (Time::from_seconds(1.0), Time::from_seconds(7.0));
    project.training.questions[0].time = Time::from_seconds(8.0);
    assert!(matches!(
        export_training::collect(&project, range),
        Err(HtmlError::TrainingInvalid)
    ));
    project.training.questions[0].time = Time::from_seconds(1.0);
    project.training.hotspots[0].target = Time::ZERO;
    assert!(matches!(
        export_training::collect(&project, range),
        Err(HtmlError::TrainingRange)
    ));
    project.training.hotspots[0].end = Time::from_seconds(0.5);
    assert!(
        export_training::collect(&project, range)
            .unwrap()
            .hotspots
            .is_empty()
    );
    project.training.hotspots[0].start = Time(i64::MAX - 2);
    project.training.hotspots[0].end = Time(i64::MAX - 1);
    project.training.hotspots[0].target = Time::ZERO;
    project.timeline.tracks[0].clips[0].duration = Time(i64::MAX);
    assert!(matches!(
        export_training::collect(&project, (Time::ZERO, Time(i64::MAX))),
        Err(HtmlError::TrainingTime)
    ));
}

#[test]
fn simultaneous_questions_have_stable_order_and_training_assets_are_conditional() {
    let dir = tempfile::tempdir().unwrap();
    let mut project = project();
    project.training.questions = vec![question(9, 1.0, "Nine"), question(2, 1.0, "Two")];
    let job = job(&project, dir.path());
    let view = export_training::collect(&project, job.video.range).unwrap();
    assert_eq!(
        view.questions
            .iter()
            .map(|item| item.source.id)
            .collect::<Vec<_>>(),
        [2, 9]
    );
    fixture::run(&project, &job, &AtomicBool::new(false), &mut |_| {}).unwrap();
    let file = fs::File::open(&job.destination).unwrap();
    let mut archive = zip::ZipArchive::new(file).unwrap();
    assert_eq!(archive.len(), 6);
    let names: Vec<_> = (0..archive.len())
        .map(|i| archive.by_index(i).unwrap().name().unwrap().into_owned())
        .collect();
    assert_eq!(
        names,
        [
            "index.html",
            "player.css",
            "player.js",
            "training.css",
            "training.js",
            "video.mp4"
        ]
    );
    let mut script = String::new();
    archive
        .by_name("training.js")
        .unwrap()
        .read_to_string(&mut script)
        .unwrap();
    assert!(script.contains("video.play()"));
    assert!(!script.contains("innerHTML") && !script.contains("fetch("));
    project.training = Default::default();
    let empty = document::build(&project, &job).unwrap();
    assert!(!empty.training);
    assert!(!empty.html.contains("training.js") && !empty.html.contains("training-video"));
}

#[test]
fn question_types_and_weights_export_only_when_used_with_localized_true_false() {
    let dir = tempfile::tempdir().unwrap();
    let mut project = project();
    project.training.hotspots.clear();
    let mut multiple = question(2, 3.0, "Pick <all>");
    multiple.choices = vec!["Red <b>".into(), "Green & co".into(), "Blue".into()];
    multiple.kind = QuestionKind::MultipleAnswers;
    multiple.correct = 0;
    multiple.correct_choices = vec![0, 2];
    multiple.weight = 3;
    let mut true_false = question(5, 4.0, "Is it so?");
    true_false.kind = QuestionKind::TrueFalse;
    true_false.choices = vec!["Stored <true>".into(), "Stored false".into()];
    true_false.correct = 1;
    true_false.weight = 2;
    project.training.questions = vec![question(1, 1.0, "One"), multiple, true_false];
    project.training.validate().unwrap();
    for (language, yes, no) in [
        (Language::English, "True", "False"),
        (Language::German, "Wahr", "Falsch"),
        (Language::Russian, "Верно", "Неверно"),
    ] {
        let mut options = fixture::options();
        options.range = Some((Time::from_seconds(1.0), Time::from_seconds(7.0)));
        let job = build_job(
            &project,
            &options,
            dir.path().join("quiz.zip"),
            "Quiz",
            language,
        )
        .unwrap();
        let html = document::build(&project, &job).unwrap().html;
        // Single choice worth one point keeps its original attributes.
        assert!(html.contains(
            "<article data-question-id=\"1\" data-question-time=\"0\" data-correct=\"1\"><p class=\"question-prompt\">One</p>"
        ));
        assert!(html.contains(
            "<article data-question-id=\"2\" data-question-time=\"2\" data-correct=\"0 2\" data-kind=\"multiple\" data-weight=\"3\"><p class=\"question-prompt\">Pick &lt;all&gt;</p><ol class=\"question-choices\"><li>Red &lt;b&gt;</li><li>Green &amp; co</li><li>Blue</li></ol>"
        ));
        // True/false shows the export language's fixed labels, never the saved texts.
        assert!(html.contains(&format!(
            "<article data-question-id=\"5\" data-question-time=\"3\" data-correct=\"1\" data-kind=\"true-false\" data-weight=\"2\"><p class=\"question-prompt\">Is it so?</p><ol class=\"question-choices\"><li>{yes}</li><li>{no}</li></ol>"
        )));
        assert!(!html.contains("Stored"));
        let hint = ct_i18n::Translator::new(language).format("html-player-select-all", None);
        assert_eq!(
            html.matches(&format!(
                "<span data-training-label=\"select-all\">{hint}</span>"
            ))
            .count(),
            1
        );
        assert!(!html.contains("<script>") && !html.contains("<b>"));
    }

    // Without a multiple-answer question in the range, no hint label is exported.
    let mut options = fixture::options();
    options.range = Some((Time::from_seconds(3.5), Time::from_seconds(7.0)));
    let job = build_job(
        &project,
        &options,
        dir.path().join("rest.zip"),
        "Quiz",
        Language::English,
    )
    .unwrap();
    let html = document::build(&project, &job).unwrap().html;
    assert!(html.contains("data-kind=\"true-false\""));
    assert!(!html.contains("data-kind=\"multiple\"") && !html.contains("select-all"));
}

#[test]
fn single_choice_documents_carry_no_new_markup() {
    let dir = tempfile::tempdir().unwrap();
    let project = project();
    assert!(!project.training.uses_question_types_or_weights());
    let html = document::build(&project, &job(&project, dir.path()))
        .unwrap()
        .html;
    for marker in ["data-kind", "data-weight", "select-all", "question-hint"] {
        assert!(!html.contains(marker), "{marker}");
    }
    assert!(html.contains(
        "<article data-question-id=\"2\" data-question-time=\"2\" data-correct=\"1\"><p class=\"question-prompt\">Second</p><ol class=\"question-choices\"><li>Wrong &lt;b&gt;</li><li>Right &amp; good</li></ol>"
    ));
}

#[test]
fn player_scores_weighted_all_or_nothing_answers_and_resumes_selections() {
    // Browser behaviour is covered by tools/training_acceptance/quiz_types.mjs; these
    // checks pin the deterministic scoring contract the shipped scripts implement.
    let player = include_str!("../training.js");
    for contract in [
        "input.type = active.multiple ? \"checkbox\" : \"radio\";",
        "answer.every((choice, order) => choice === question.correct[order])",
        "points: sum.points + question.weight",
        "points * 100 >= threshold * totalWeight",
        "Math.floor(points * 100 / totalWeight)",
        "fieldset.setAttribute(\"aria-describedby\", hint.id);",
    ] {
        assert!(player.contains(contract), "{contract}");
    }
    assert!(!player.contains("innerHTML") && !player.contains("Math.random"));
    let scorm = include_str!("../scorm12.js");
    assert!(scorm.contains("const ANSWERS = /^(?:-|[0-7]|x[0-9a-f]{2})*$/;"));
}
