//! Format 49: question types (multiple answers, true/false) and weights are written
//! only when used; single-choice projects keep their exact older bytes.

use super::*;
use crate::{Project, ProjectError};

fn single(id: u64) -> Question {
    Question {
        id,
        time: Time::from_millis(1000),
        prompt: "Pick one".into(),
        choices: vec!["First".into(), "Second".into(), "Third".into()],
        correct: 1,
        correct_feedback: String::new(),
        incorrect_feedback: String::new(),
        kind: QuestionKind::SingleChoice,
        correct_choices: Vec::new(),
        weight: 1,
    }
}

fn multiple(id: u64) -> Question {
    Question {
        kind: QuestionKind::MultipleAnswers,
        correct: 0,
        correct_choices: vec![0, 2],
        weight: 3,
        ..single(id)
    }
}

fn true_false(id: u64) -> Question {
    Question {
        kind: QuestionKind::TrueFalse,
        choices: vec!["True".into(), "False".into()],
        correct: 1,
        weight: 2,
        ..single(id)
    }
}

fn project(questions: Vec<Question>) -> Project {
    let mut project = Project::default();
    project.training.questions = questions;
    project
}

#[test]
fn single_choice_projects_keep_format_20_and_their_exact_bytes() {
    let project = project(vec![single(1), single(2)]);
    assert_eq!(project.required_version(), 20);
    let json = project.to_json(None).unwrap();
    assert!(json.contains("\"version\": 20,"), "{json}");
    for key in ["\"kind\"", "\"correct_choices\"", "\"weight\""] {
        assert!(!json.contains(key), "{key} in {json}");
    }
    let loaded = Project::from_json(&json, None).unwrap();
    assert_eq!(loaded, project);
    assert_eq!(loaded.to_json(None).unwrap(), json);
    // A format 20 file written before format 49 existed loads unchanged.
    let old = json.replace("\"version\": 20", "\"version\": 46");
    let loaded = Project::from_json(&old, None).unwrap();
    assert_eq!(
        loaded.training.questions[0].kind,
        QuestionKind::SingleChoice
    );
    assert_eq!(loaded.training.questions[0].weight, 1);
    assert_eq!(loaded.to_json(None).unwrap(), json);
}

#[test]
fn version_49_only_when_a_type_or_weight_is_used() {
    assert!(
        !project(vec![single(1)])
            .training
            .uses_question_types_or_weights()
    );
    for question in [multiple(1), true_false(1)] {
        assert_eq!(project(vec![question]).required_version(), 49);
    }
    let mut weighted = single(1);
    weighted.weight = 2;
    assert_eq!(project(vec![weighted.clone()]).required_version(), 49);
    // One used question is enough; removing every use restores the older format.
    let mut mixed = project(vec![single(1), weighted]);
    assert_eq!(mixed.required_version(), 49);
    mixed.training.questions[1].weight = 1;
    assert_eq!(mixed.required_version(), 20);
    // A multiple-answer question with a single correct choice is still that type.
    let mut one = multiple(1);
    one.correct_choices = vec![1];
    one.correct = 1;
    one.weight = 1;
    assert_eq!(project(vec![one]).required_version(), 49);
}

#[test]
fn question_types_and_weights_round_trip() {
    let project = project(vec![single(1), multiple(2), true_false(3)]);
    let json = project.to_json(None).unwrap();
    assert!(json.contains("\"version\": 49,"), "{json}");
    assert!(json.contains("\"kind\": \"MultipleAnswers\""), "{json}");
    assert!(json.contains("\"kind\": \"TrueFalse\""), "{json}");
    assert!(json.contains("\"weight\": 3"), "{json}");
    assert_eq!(json.matches("\"kind\"").count(), 2, "{json}");
    assert_eq!(json.matches("\"correct_choices\"").count(), 1, "{json}");
    let loaded = Project::from_json(&json, None).unwrap();
    assert_eq!(loaded, project);
    assert_eq!(loaded.to_json(None).unwrap(), json);
    assert_eq!(loaded.training.questions[1].correct_set(), [0, 2]);
    assert_eq!(loaded.training.questions[2].correct_set(), [1]);
    assert_eq!(loaded.training.questions[0].correct_set(), [1]);
}

#[test]
fn older_formats_cannot_hold_question_types_or_weights() {
    let mut weighted = single(1);
    weighted.weight = 5;
    for question in [multiple(1), true_false(1), weighted] {
        let json = project(vec![question])
            .to_json(None)
            .unwrap()
            .replace("\"version\": 49", "\"version\": 48");
        assert!(matches!(
            Project::from_json(&json, None),
            Err(ProjectError::Invalid(message)) if message.contains("format 49")
        ));
    }
}

#[test]
fn every_type_needs_a_valid_answer_key_and_weight() {
    let check = |question: Question| {
        Training {
            questions: vec![question],
            ..Training::default()
        }
        .validate()
    };
    check(single(1)).unwrap();
    check(multiple(1)).unwrap();
    check(true_false(1)).unwrap();

    // Single choice: one valid index, no answer list.
    let mut q = single(1);
    q.correct = 3;
    assert!(check(q).is_err());
    let mut q = single(1);
    q.correct_choices = vec![1];
    assert!(check(q).is_err(), "only multiple answers list choices");

    // Multiple answers: at least one correct choice, ascending, in range, mirrored.
    for (set, correct) in [
        (vec![], 0),
        (vec![3], 3),
        (vec![2, 0], 2),
        (vec![0, 0], 0),
        (vec![0, 2], 2),
    ] {
        let mut q = multiple(1);
        q.correct_choices = set.clone();
        q.correct = correct;
        assert!(check(q).is_err(), "{set:?} / {correct}");
    }
    for (set, correct) in [(vec![1], 1), (vec![0, 1, 2], 0)] {
        let mut q = multiple(1);
        q.correct_choices = set;
        q.correct = correct;
        check(q).unwrap();
    }
    let mut q = multiple(1);
    q.choices.truncate(1);
    q.correct_choices = vec![0];
    assert!(check(q).is_err(), "one choice");
    let mut q = multiple(1);
    q.choices = (0..9).map(|n| n.to_string()).collect();
    assert!(check(q).is_err(), "nine choices");

    // True/false: exactly two options and one of them correct.
    let mut q = true_false(1);
    q.choices.push("Maybe".into());
    assert!(check(q).is_err(), "three options");
    let mut q = true_false(1);
    q.choices.pop();
    q.correct = 0;
    assert!(check(q).is_err(), "one option");
    let mut q = true_false(1);
    q.correct = 2;
    assert!(check(q).is_err());
    let mut q = true_false(1);
    q.correct_choices = vec![1];
    assert!(check(q).is_err());

    // Weights are positive whole points up to the limit.
    for (weight, valid) in [
        (0, false),
        (1, true),
        (MAX_WEIGHT, true),
        (MAX_WEIGHT + 1, false),
    ] {
        let mut q = single(1);
        q.weight = weight;
        assert_eq!(check(q).is_ok(), valid, "{weight}");
    }
}

#[test]
fn invalid_saved_answer_keys_and_weights_refuse_to_load_and_save() {
    let good = serde_json::to_value(project(vec![multiple(1), true_false(2)])).unwrap();
    for (index, field, bad) in [
        (0, "correct_choices", serde_json::json!([])),
        (0, "correct_choices", serde_json::json!([2, 0])),
        (0, "weight", serde_json::json!(0)),
        (0, "weight", serde_json::json!(101)),
        (0, "weight", serde_json::json!(-1)),
        (0, "kind", serde_json::json!("Essay")),
        (1, "choices", serde_json::json!(["Yes", "No", "Maybe"])),
        (1, "correct_choices", serde_json::json!([0])),
    ] {
        let mut json = good.clone();
        json["version"] = serde_json::json!(49);
        json["training"]["questions"][index][field] = bad.clone();
        assert!(
            Project::from_json(&json.to_string(), None).is_err(),
            "{field}: {bad}"
        );
    }
    let mut project = project(vec![multiple(1)]);
    project.training.questions[0].correct_choices.clear();
    assert!(project.to_json(None).is_err());
}
