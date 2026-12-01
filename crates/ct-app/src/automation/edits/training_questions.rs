//! Explicit root training-question IDs, candidate validation and atomic metadata publication.
use super::super::protocol::{TrainingQuestionInput, U64, valid_training_question_input};
use ct_model::{
    EditError, Project, Time,
    training::{Question, Training},
};
use std::collections::HashSet;

fn unlocked(project: &Project) -> ct_model::EditResult<()> {
    if project.timeline.tracks.iter().any(|track| track.locked) {
        return Err(EditError::Locked);
    }
    Ok(())
}
fn unambiguous(training: &Training) -> ct_model::EditResult<()> {
    let mut ids = HashSet::new();
    for id in training
        .questions
        .iter()
        .map(|q| q.id)
        .chain(training.hotspots.iter().map(|h| h.id))
    {
        if id == 0 || !ids.insert(id) {
            return Err(EditError::UnsupportedGroup(
                "training identities must be positive and globally unambiguous".into(),
            ));
        }
    }
    Ok(())
}
pub(super) fn upsert(
    project: &mut Project,
    input: &TrainingQuestionInput,
) -> ct_model::EditResult<()> {
    unlocked(project)?;
    // Direct typed calls enforce the same size/choice/correct/time/NUL policy as wire admission.
    if !valid_training_question_input(input) {
        return Err(EditError::InvalidTime);
    }
    unambiguous(&project.training)?;
    if project.training.hotspots.iter().any(|h| h.id == input.id.0) {
        return Err(EditError::UnsupportedGroup(
            "question ID is already used by a hotspot".into(),
        ));
    }
    // The wire input only describes single-choice questions worth one point, and
    // inspect_training does not report type or points. Replacing a multiple-answer,
    // true/false or weighted question would silently drop its type, answer key and
    // points, so such a question is only edited in the Training editor.
    if project
        .training
        .questions
        .iter()
        .any(|q| q.id == input.id.0 && q.uses_type_or_weight())
    {
        return Err(EditError::UnsupportedGroup(
            "question type and points are edited in the Training editor; automation replaces only single-choice questions worth 1 point".into(),
        ));
    }
    let question = Question {
        id: input.id.0,
        time: Time(input.time.0),
        prompt: input.prompt.clone(),
        choices: input.choices.clone(),
        correct: usize::from(input.correct),
        correct_feedback: input.correct_feedback.clone(),
        incorrect_feedback: input.incorrect_feedback.clone(),
        kind: ct_model::training::QuestionKind::SingleChoice,
        correct_choices: Vec::new(),
        weight: 1,
    };
    let mut candidate = project.training.clone();
    if let Some(index) = candidate.questions.iter().position(|q| q.id == input.id.0) {
        candidate.questions[index] = question;
    } else {
        candidate.questions.push(question);
    }
    // Saved shape/content only, never validate_for_duration: out-of-content root times remain saveable.
    candidate.validate().map_err(EditError::UnsupportedGroup)?;
    if candidate != project.training {
        project.training = candidate;
    }
    Ok(())
}
pub(super) fn remove(project: &mut Project, id: U64) -> ct_model::EditResult<()> {
    unlocked(project)?;
    if id.0 == 0 {
        return Err(EditError::InvalidTime);
    }
    // Check the pre-removal global namespace so a collision cannot be "repaired"
    // by silently choosing which same-ID item the destructive request meant.
    unambiguous(&project.training)?;
    let index = project
        .training
        .questions
        .iter()
        .position(|q| q.id == id.0)
        .ok_or(EditError::NotFound)?;
    let mut candidate = project.training.clone();
    candidate.questions.remove(index);
    candidate.validate().map_err(EditError::UnsupportedGroup)?;
    if candidate != project.training {
        project.training = candidate;
    }
    Ok(())
}

#[cfg(test)]
#[path = "training_questions/tests.rs"]
mod tests;
