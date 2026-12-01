//! Real authoring buttons/text controls with generated model-only content.
use super::*;
use crate::failure_artifacts::FailureArtifacts;
use ct_app::actions::Action;
use ct_model::{Clip, ClipSource, Time};
use egui::accesskit::Role;

fn button(h: &mut Harness<'static, Option<EditorApp>>, key: &str) {
    let label = ct_i18n::tr(key);
    h.get_by_role_and_label(Role::Button, &label).scroll_to_me();
    h.run_idle();
    let node = h.get_by_role_and_label(Role::Button, &label);
    assert!(!node.accesskit_node().is_disabled(), "enabled {key}");
    node.click();
    h.run_idle();
}

fn set_fraction(h: &mut Harness<'static, Option<EditorApp>>, key: &str, value: f64) {
    let label = ct_i18n::tr(key);
    h.get_by_role_and_label(Role::SpinButton, &label)
        .scroll_to_me();
    h.run_idle();
    let (target_node, target_tree) = h
        .get_by_role_and_label(Role::SpinButton, &label)
        .accesskit_node()
        .locate();
    h.event(egui::Event::AccessKitActionRequest(
        egui::accesskit::ActionRequest {
            target_node,
            target_tree,
            action: egui::accesskit::Action::SetValue,
            data: Some(egui::accesskit::ActionData::NumericValue(value)),
        },
    ));
    h.run_idle();
}

pub fn flow() {
    for language in [Language::English, Language::German, Language::Russian] {
        localized_flow(language);
    }
}

fn localized_flow(language: Language) {
    let owned = FailureArtifacts::new("ct-x9-ui-");
    let path = owned.path().join("authored.ctproj");
    let mut h = harness_with_playback(language, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 1100.0));
    h.run_idle();
    let id = app(&mut h)
        .edit("Generated training content", |p| {
            p.timeline.insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(5.0),
                    ClipSource::Color([40, 90, 140, 255]),
                    Time::ZERO,
                    None,
                ),
            )
        })
        .unwrap();
    app(&mut h).set_selection(vec![id]);
    app(&mut h).state.playhead = Time::from_seconds(1.0);
    h.run_idle();
    let original = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    let selection = app(&mut h).state.selection.clone();
    button(&mut h, "training-title");
    button(&mut h, "training-add-question");
    let prompt = ct_i18n::tr("training-prompt");
    h.get_by_role_and_label(Role::MultilineTextInput, &prompt)
        .scroll_to_me();
    h.run_idle();
    h.get_by_role_and_label(Role::MultilineTextInput, &prompt)
        .click();
    h.run_idle();
    assert!(
        h.get_by_role_and_label(Role::MultilineTextInput, &prompt)
            .is_focused()
    );
    h.get_by_role_and_label(Role::MultilineTextInput, &prompt)
        .type_text(" — authored in UI");
    h.run_idle();
    let correct = format!("{} 2", ct_i18n::tr("training-correct-choice"));
    h.get_by_label(&correct).scroll_to_me();
    h.run_idle();
    h.get_by_label(&correct).click();
    h.run_idle();
    assert_eq!(
        app(&mut h).training_review.draft().unwrap().questions[0].correct,
        1
    );
    // Removing the answer key must demand another explicit choice.
    button(&mut h, "training-add-choice");
    let remove = format!("{} 2", ct_i18n::tr("training-remove-choice"));
    h.get_by_role_and_label(Role::Button, &remove)
        .scroll_to_me();
    h.run_idle();
    h.get_by_role_and_label(Role::Button, &remove).click();
    h.run_idle();
    assert!(!ct_app::training_review::can_apply(app(&mut h)));
    h.get_by_label(&correct).scroll_to_me();
    h.run_idle();
    h.get_by_label(&correct).click();
    h.run_idle();
    button(&mut h, "training-add-hotspot");
    // A decimal rectangle may meet the right/bottom edges exactly.
    for (key, value) in [
        ("training-width", 0.2),
        ("training-height", 0.2),
        ("training-x", 0.8),
        ("training-y", 0.8),
    ] {
        set_fraction(&mut h, key, value);
    }
    assert!(ct_app::training_review::can_apply(app(&mut h)));
    // A visible overhang still disables Apply; repairing it restores the draft.
    set_fraction(&mut h, "training-x", 0.81);
    assert!(!ct_app::training_review::can_apply(app(&mut h)));
    let apply_label = ct_i18n::tr("training-apply");
    assert!(
        h.get_by_role_and_label(Role::Button, &apply_label)
            .accesskit_node()
            .is_disabled()
    );
    set_fraction(&mut h, "training-x", 0.8);
    assert!(ct_app::training_review::can_apply(app(&mut h)));
    assert_eq!(app(&mut h).root_project(), &original);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    let draft = app(&mut h).training_review.draft().unwrap().clone();
    assert_eq!(draft.questions.len(), 1);
    assert_eq!(draft.hotspots.len(), 1);
    assert_eq!(draft.hotspots[0].rect, [0.8, 0.8, 0.2, 0.2]);
    assert_eq!(draft.questions[0].correct, 1);
    assert!(draft.questions[0].prompt.contains("authored in UI"));
    assert_eq!(draft.questions[0].time, Time::from_seconds(1.0));
    assert_eq!(draft.hotspots[0].start, Time::from_seconds(1.0));
    assert_eq!(draft.hotspots[0].end, Time::from_seconds(3.0));
    screenshot(&mut h, &format!("x9-authoring-{}", language.code()));
    button(&mut h, "training-apply");
    assert_eq!(&app(&mut h).root_project().training, &draft);
    assert_eq!(app(&mut h).state.selection, selection);
    assert_eq!(app(&mut h).state.playhead, Time::from_seconds(1.0));
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &original);
    assert_eq!(
        app(&mut h).doc.editor.undo_id(),
        history,
        "one Apply is one Undo"
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    let applied = app(&mut h).root_project().clone();
    let applied_history = app(&mut h).doc.editor.undo_id();
    button(&mut h, "training-title");
    button(&mut h, "training-apply");
    assert_eq!(
        app(&mut h).doc.editor.undo_id(),
        applied_history,
        "true no-op"
    );
    button(&mut h, "training-title");
    button(&mut h, "training-add-question");
    button(&mut h, "training-cancel");
    assert_eq!(app(&mut h).root_project(), &applied);
    assert_eq!(app(&mut h).doc.editor.undo_id(), applied_history);
    button(&mut h, "training-title");
    button(&mut h, "training-add-question");
    app(&mut h).clear_selection();
    app(&mut h).set_selection(selection);
    h.run_idle();
    assert!(
        app(&mut h).training_review.is_stale(),
        "away/back stays stale"
    );
    let label = ct_i18n::tr("training-apply");
    assert!(
        h.get_by_role_and_label(Role::Button, &label)
            .accesskit_node()
            .is_disabled()
    );
    button(&mut h, "training-cancel");
    app(&mut h).doc.save_as(&path).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let reopened = ct_app::document::Document::open(&path).unwrap();
    assert_eq!(reopened.root_project().training, draft);
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    app(&mut h).doc = reopened;
    button(&mut h, "training-title");
    assert_eq!(app(&mut h).training_review.draft(), Some(&draft));
    button(&mut h, "training-cancel");
    // The UI intentionally treats any locked root track, including empty ones,
    // as a refusal for this global metadata editor.
    app(&mut h)
        .edit("Generated root lock", |p| {
            p.timeline.tracks[0].locked = true;
            Ok(())
        })
        .unwrap();
    h.run_idle();
    assert!(!app(&mut h).is_enabled(Action::Training));
}

fn click(h: &mut Harness<'static, Option<EditorApp>>, role: Role, label: &str) {
    h.get_by_role_and_label(role, label).scroll_to_me();
    h.run_idle();
    h.get_by_role_and_label(role, label).click();
    h.run_idle();
}

/// Multiple answers, true/false and weights through the real controls: one Apply is
/// one Undo step and the result saves as format 49.
pub fn quiz_types() {
    for language in [Language::English, Language::German, Language::Russian] {
        localized_quiz_types(language);
    }
}

fn localized_quiz_types(language: Language) {
    use ct_model::training::QuestionKind;
    let owned = FailureArtifacts::new("ct-x9-quiz-");
    let path = owned.path().join("quiz.ctproj");
    let mut h = harness_with_playback(language, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 1100.0));
    h.run_idle();
    let id = app(&mut h)
        .edit("Generated quiz content", |p| {
            p.timeline.insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(5.0),
                    ClipSource::Color([40, 90, 140, 255]),
                    Time::ZERO,
                    None,
                ),
            )
        })
        .unwrap();
    app(&mut h).set_selection(vec![id]);
    app(&mut h).state.playhead = Time::from_seconds(1.0);
    h.run_idle();
    let original = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    let draft = |h: &mut Harness<'static, Option<EditorApp>>| {
        app(h).training_review.draft().unwrap().clone()
    };
    let correct = |n: usize| format!("{} {n}", ct_i18n::tr("training-correct-choice"));
    button(&mut h, "training-title");
    button(&mut h, "training-add-question");
    click(
        &mut h,
        Role::RadioButton,
        &ct_i18n::tr("training-type-multiple"),
    );
    let question = draft(&mut h).questions[0].clone();
    assert_eq!(question.kind, QuestionKind::MultipleAnswers);
    assert_eq!(
        question.correct_choices,
        [0],
        "the single answer carries over"
    );
    // Checkboxes add and remove correct choices independently.
    click(&mut h, Role::CheckBox, &correct(2));
    assert_eq!(draft(&mut h).questions[0].correct_choices, [0, 1]);
    click(&mut h, Role::CheckBox, &correct(1));
    click(&mut h, Role::CheckBox, &correct(2));
    assert!(draft(&mut h).questions[0].correct_choices.is_empty());
    assert!(!ct_app::training_review::can_apply(app(&mut h)));
    assert!(
        h.query_by_label(&ct_i18n::tr("training-needs-correct"))
            .is_some()
    );
    // The model's English message is not shown next to the localized hint.
    assert!(
        h.query_by_label_contains("multiple-answer question needs")
            .is_none()
    );
    click(&mut h, Role::CheckBox, &correct(1));
    click(&mut h, Role::CheckBox, &correct(2));
    assert_eq!(draft(&mut h).questions[0].correct_choices, [0, 1]);
    set_fraction(&mut h, "training-weight", 3.0);
    assert_eq!(draft(&mut h).questions[0].weight, 3);
    assert!(ct_app::training_review::can_apply(app(&mut h)));
    // An accidental true/false detour before Apply restores the typed choices and key.
    button(&mut h, "training-add-choice");
    let typed = draft(&mut h).questions[0].clone();
    assert_eq!(typed.choices.len(), 3);
    click(
        &mut h,
        Role::RadioButton,
        &ct_i18n::tr("training-type-true-false"),
    );
    assert_eq!(
        draft(&mut h).questions[0].choices,
        [ct_i18n::tr("training-true"), ct_i18n::tr("training-false")]
    );
    click(
        &mut h,
        Role::RadioButton,
        &ct_i18n::tr("training-type-multiple"),
    );
    assert_eq!(draft(&mut h).questions[0], typed);
    // A second question becomes true/false with fixed, non-removable options.
    button(&mut h, "training-add-question");
    click(
        &mut h,
        Role::RadioButton,
        &ct_i18n::tr("training-type-true-false"),
    );
    click(&mut h, Role::RadioButton, &ct_i18n::tr("training-false"));
    let question = draft(&mut h).questions[1].clone();
    assert_eq!(question.kind, QuestionKind::TrueFalse);
    assert_eq!(
        question.choices,
        [ct_i18n::tr("training-true"), ct_i18n::tr("training-false")]
    );
    assert_eq!(question.correct, 1);
    let remove = format!("{} 1", ct_i18n::tr("training-remove-choice"));
    assert!(h.query_by_role_and_label(Role::Button, &remove).is_none());
    assert!(ct_app::training_review::can_apply(app(&mut h)));
    // Nothing reaches the project before Apply.
    assert_eq!(app(&mut h).root_project(), &original);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    let applied = draft(&mut h);
    screenshot(&mut h, &format!("x9-quiz-types-{}", language.code()));
    button(&mut h, "training-apply");
    assert_eq!(app(&mut h).root_project().training, applied);
    assert_eq!(app(&mut h).root_project().required_version(), 49);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &original);
    assert_eq!(
        app(&mut h).doc.editor.undo_id(),
        history,
        "one Apply is one Undo"
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project().training, applied);
    app(&mut h).doc.save_as(&path).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    assert!(String::from_utf8_lossy(&bytes).contains("\"version\": 49"));
    let reopened = ct_app::document::Document::open(&path).unwrap();
    assert_eq!(reopened.root_project().training, applied);
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
}
