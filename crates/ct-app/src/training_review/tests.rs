//! Draft question type edits keep a canonical, validated answer key.
use super::*;

fn question() -> Question {
    Question {
        id: 1,
        time: Time::ZERO,
        prompt: "Prompt".into(),
        choices: vec!["A".into(), "B".into(), "C".into()],
        correct: 1,
        correct_feedback: String::new(),
        incorrect_feedback: String::new(),
        kind: QuestionKind::SingleChoice,
        correct_choices: Vec::new(),
        weight: 1,
    }
}

fn valid(question: &Question) -> bool {
    Training {
        questions: vec![question.clone()],
        ..Training::default()
    }
    .validate()
    .is_ok()
}

#[test]
fn type_changes_keep_the_first_correct_choice_where_possible() {
    let mut saved = SavedChoicesById::new();
    let mut q = question();
    set_kind(&mut q, QuestionKind::MultipleAnswers, &mut saved);
    assert_eq!((q.correct, q.correct_choices.as_slice()), (1, &[1][..]));
    assert!(valid(&q));
    set_choice_correct(&mut q, 2, true);
    set_choice_correct(&mut q, 0, true);
    assert_eq!(
        (q.correct, q.correct_choices.as_slice()),
        (0, &[0, 1, 2][..])
    );
    assert!(valid(&q));
    // Back to single choice: the first correct choice remains, the list goes.
    set_kind(&mut q, QuestionKind::SingleChoice, &mut saved);
    assert_eq!((q.correct, q.correct_choices.len()), (0, 0));
    assert!(valid(&q));
    // True/false replaces the choices with the two fixed options.
    q.correct = 2;
    set_kind(&mut q, QuestionKind::TrueFalse, &mut saved);
    assert_eq!(q.choices.len(), 2);
    assert!(q.choices.iter().all(|choice| !choice.trim().is_empty()));
    assert_eq!(
        q.correct, 0,
        "an index past the two options falls back to true"
    );
    assert!(valid(&q));
    // A true/false question without kept choices (e.g. a saved one) keeps the
    // pair and its answer when it becomes another type.
    let mut loaded = q.clone();
    loaded.correct = 1;
    set_kind(
        &mut loaded,
        QuestionKind::MultipleAnswers,
        &mut SavedChoicesById::new(),
    );
    assert_eq!(loaded.choices, q.choices);
    assert_eq!(
        (loaded.correct, loaded.correct_choices.as_slice()),
        (1, &[1][..])
    );
    assert!(valid(&loaded));
    // The same type again changes nothing.
    let before = loaded.clone();
    set_kind(&mut loaded, QuestionKind::MultipleAnswers, &mut saved);
    assert_eq!(loaded, before);
}

#[test]
fn leaving_true_false_before_apply_restores_the_typed_choices_and_key() {
    let mut saved = SavedChoicesById::new();
    // Single choice with four typed choices -> true/false by mistake -> back.
    let mut q = question();
    q.choices.push("D".into());
    q.correct = 3;
    let original = q.clone();
    set_kind(&mut q, QuestionKind::TrueFalse, &mut saved);
    assert_eq!(q.choices.len(), 2);
    q.correct = 1;
    assert!(valid(&q));
    set_kind(&mut q, QuestionKind::SingleChoice, &mut saved);
    assert_eq!(q, original);
    assert!(saved.is_empty());
    // Multiple answers keep their whole key through a true/false detour, also
    // when they come back as single choice (first correct choice).
    set_kind(&mut q, QuestionKind::MultipleAnswers, &mut saved);
    set_choice_correct(&mut q, 1, true);
    assert_eq!(q.correct_choices, [1, 3]);
    let multiple = q.clone();
    set_kind(&mut q, QuestionKind::TrueFalse, &mut saved);
    set_kind(&mut q, QuestionKind::MultipleAnswers, &mut saved);
    assert_eq!(q, multiple);
    set_kind(&mut q, QuestionKind::TrueFalse, &mut saved);
    set_kind(&mut q, QuestionKind::SingleChoice, &mut saved);
    assert_eq!(q.choices, original.choices);
    assert_eq!((q.correct, q.correct_choices.len()), (1, 0));
    assert!(valid(&q));
    // Kept choices are per question: another question's detour does not mix them.
    let mut other = question();
    other.id = 2;
    other.choices = vec!["X".into(), "Y".into()];
    other.correct = 0;
    set_kind(&mut q, QuestionKind::TrueFalse, &mut saved);
    set_kind(&mut other, QuestionKind::TrueFalse, &mut saved);
    set_kind(&mut other, QuestionKind::SingleChoice, &mut saved);
    set_kind(&mut q, QuestionKind::SingleChoice, &mut saved);
    assert_eq!(other.choices, ["X", "Y"]);
    assert_eq!(q.choices, original.choices);
    assert!(saved.is_empty());
}

#[test]
fn an_empty_answer_key_stays_invalid_until_a_choice_is_marked() {
    let mut saved = SavedChoicesById::new();
    let mut q = question();
    set_kind(&mut q, QuestionKind::MultipleAnswers, &mut saved);
    set_choice_correct(&mut q, 1, false);
    assert!(q.correct_choices.is_empty());
    assert!(!valid(&q));
    // Switching to single choice then still demands an explicit choice.
    let mut single = q.clone();
    set_kind(&mut single, QuestionKind::SingleChoice, &mut saved);
    assert_eq!(single.correct, usize::MAX);
    assert!(!valid(&single));
    set_choice_correct(&mut q, 2, true);
    assert_eq!((q.correct, q.correct_choices.as_slice()), (2, &[2][..]));
    assert!(valid(&q));
    // Out-of-range and wrong-type toggles are ignored.
    set_choice_correct(&mut q, 9, true);
    assert_eq!(q.correct_choices, [2]);
    let mut other = question();
    set_choice_correct(&mut other, 0, true);
    assert_eq!(other, question());
}

#[test]
fn removing_choices_shifts_every_correct_index() {
    let mut saved = SavedChoicesById::new();
    let mut q = question();
    q.choices.push("D".into());
    set_kind(&mut q, QuestionKind::MultipleAnswers, &mut saved);
    set_choice_correct(&mut q, 3, true);
    set_choice_correct(&mut q, 0, true);
    assert_eq!(q.correct_choices, [0, 1, 3]);
    remove_choice(&mut q, 1);
    assert_eq!(q.choices, ["A", "C", "D"]);
    assert_eq!((q.correct, q.correct_choices.as_slice()), (0, &[0, 2][..]));
    assert!(valid(&q));
    remove_choice(&mut q, 0);
    assert_eq!((q.correct, q.correct_choices.as_slice()), (1, &[1][..]));
    assert!(valid(&q));
    // Two choices are the minimum, and true/false keeps its fixed pair.
    let before = q.clone();
    remove_choice(&mut q, 0);
    assert_eq!(q, before);
    set_kind(&mut q, QuestionKind::TrueFalse, &mut saved);
    q.choices.push("extra".into());
    remove_choice(&mut q, 0);
    assert_eq!(q.choices.len(), 3);

    // Single choice: removing the correct choice demands another explicit choice.
    let mut single = question();
    remove_choice(&mut single, 1);
    assert_eq!(single.correct, usize::MAX);
    assert!(!valid(&single));
    let mut single = question();
    single.choices.push("D".into());
    single.correct = 3;
    remove_choice(&mut single, 0);
    assert_eq!(single.correct, 2);
    assert!(valid(&single));
}
