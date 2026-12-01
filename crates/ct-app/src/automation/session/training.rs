//! Accepted root metadata only, even while the editor focuses a nested Group.
use super::*;

impl Session {
    pub(super) fn inspect_training(
        &self,
        app: &EditorApp,
        question_offset: u64,
        hotspot_offset: u64,
        limit: u32,
    ) -> TrainingInspection {
        let training = &app.root_project().training;
        let questions: Vec<_> = suffix(&training.questions, question_offset)
            .iter()
            .take(limit as usize)
            .enumerate()
            .map(|(index, question)| TrainingQuestionInfo {
                id: U64(question.id),
                index: U64(question_offset + index as u64),
                time: I64(question.time.ticks()),
                prompt: text(&question.prompt),
                choices: question
                    .choices
                    .iter()
                    .take(MAX_TRAINING_CHOICES)
                    .map(|choice| text(choice))
                    .collect(),
                choice_count: U64(question.choices.len() as u64),
                choices_truncated: question.choices.len() > MAX_TRAINING_CHOICES,
                correct: U64(question.correct as u64),
                correct_feedback: text(&question.correct_feedback),
                incorrect_feedback: text(&question.incorrect_feedback),
            })
            .collect();
        let hotspots: Vec<_> = suffix(&training.hotspots, hotspot_offset)
            .iter()
            .take(limit as usize)
            .enumerate()
            .map(|(index, hotspot)| TrainingHotspotInfo {
                id: U64(hotspot.id),
                index: U64(hotspot_offset + index as u64),
                label: text(&hotspot.label),
                start: I64(hotspot.start.ticks()),
                end: I64(hotspot.end.ticks()),
                target: I64(hotspot.target.ticks()),
                rect: rect(hotspot.rect),
            })
            .collect();
        TrainingInspection {
            document: self.document_ref(app),
            pass_percent: training.pass_percent,
            question_count: U64(training.questions.len() as u64),
            hotspot_count: U64(training.hotspots.len() as u64),
            next_question_offset: next(question_offset, questions.len(), training.questions.len()),
            next_hotspot_offset: next(hotspot_offset, hotspots.len(), training.hotspots.len()),
            questions,
            hotspots,
        }
    }
}

fn suffix<T>(rows: &[T], offset: u64) -> &[T] {
    usize::try_from(offset)
        .ok()
        .and_then(|offset| rows.get(offset..))
        .unwrap_or(&[])
}

fn next(offset: u64, returned: usize, total: usize) -> Option<U64> {
    offset
        .checked_add(returned as u64)
        .filter(|&next| next < total as u64)
        .map(U64)
}

fn text(value: &str) -> TrainingText {
    let mut end = value.len().min(MAX_TRAINING_TEXT_BYTES);
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    TrainingText {
        text: value[..end].to_owned(),
        truncated: end != value.len(),
    }
}

fn rect(value: [f64; 4]) -> TrainingRect {
    match value.map(TrainingFloat::from_saved) {
        [Some(x), Some(y), Some(width), Some(height)] => TrainingRect::Finite {
            value: [x, y, width, height],
        },
        _ => TrainingRect::Invalid {},
    }
}

#[cfg(test)]
#[path = "training/tests.rs"]
mod tests;
