//! Root-composition training metadata. Rendering and learner attempts stay separate.
//!
//! Times are absolute composition ticks. Clip edits do not move this metadata;
//! stale times remain saveable and require correction before HTML publication.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::Time;

pub const MAX_QUESTIONS: usize = 256;
pub const MAX_HOTSPOTS: usize = 256;
pub const MAX_TEXT_BYTES: usize = 8192;
pub const MAX_TOTAL_TEXT_BYTES: usize = 1024 * 1024;
/// Most points one question can be worth.
pub const MAX_WEIGHT: u32 = 100;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Training {
    pub pass_percent: u8,
    pub questions: Vec<Question>,
    pub hotspots: Vec<Hotspot>,
}

impl Default for Training {
    fn default() -> Self {
        Self {
            pass_percent: 80,
            questions: Vec::new(),
            hotspots: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    pub id: u64,
    pub time: Time,
    pub prompt: String,
    pub choices: Vec<String>,
    /// The correct choice; for multiple answers the first of `correct_choices`.
    pub correct: usize,
    pub correct_feedback: String,
    pub incorrect_feedback: String,
    /// Format 49: how the question is answered (single choice when absent).
    #[serde(default, skip_serializing_if = "QuestionKind::is_single_choice")]
    pub kind: QuestionKind,
    /// Format 49: every correct choice of a multiple-answer question, ascending.
    /// Empty for the other kinds.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub correct_choices: Vec<usize>,
    /// Format 49: points for a correct answer (1 when absent).
    #[serde(default = "default_weight", skip_serializing_if = "is_default_weight")]
    pub weight: u32,
}

/// How a question is answered and scored.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuestionKind {
    /// Exactly one correct choice.
    #[default]
    SingleChoice,
    /// Several choices may be correct. Scoring is all or nothing: the learner's
    /// selection must equal `correct_choices` exactly.
    MultipleAnswers,
    /// Two options, true then false. Their labels are fixed by the type and
    /// localized at export; the saved choice texts are not shown to learners.
    TrueFalse,
}

impl QuestionKind {
    pub fn is_single_choice(&self) -> bool {
        *self == Self::SingleChoice
    }
}

fn default_weight() -> u32 {
    1
}

fn is_default_weight(weight: &u32) -> bool {
    *weight == 1
}

impl Question {
    /// Whether this question needs format 49 (a type other than single choice, or
    /// a weight other than 1).
    pub fn uses_type_or_weight(&self) -> bool {
        !self.kind.is_single_choice() || self.weight != 1
    }

    /// The ascending correct choices, whatever the type.
    pub fn correct_set(&self) -> Vec<usize> {
        match self.kind {
            QuestionKind::MultipleAnswers => self.correct_choices.clone(),
            QuestionKind::SingleChoice | QuestionKind::TrueFalse => vec![self.correct],
        }
    }

    /// Validates the answer key and weight for the question's type.
    fn validate_answer_key(&self) -> Result<(), String> {
        if !(1..=MAX_WEIGHT).contains(&self.weight) {
            return Err("a question weight must be 1 to 100 points".into());
        }
        let count = self.choices.len();
        match self.kind {
            QuestionKind::SingleChoice => {
                if !(2..=8).contains(&count) || self.correct >= count {
                    return Err(
                        "a question needs 2 to 8 choices and one valid correct choice".into(),
                    );
                }
            }
            QuestionKind::TrueFalse => {
                if count != 2 || self.correct >= 2 {
                    return Err(
                        "a true/false question needs exactly two options and one correct option"
                            .into(),
                    );
                }
            }
            QuestionKind::MultipleAnswers => {
                let set = &self.correct_choices;
                if !(2..=8).contains(&count)
                    || set.is_empty()
                    || set.iter().any(|&choice| choice >= count)
                    || set.windows(2).any(|pair| pair[0] >= pair[1])
                    || self.correct != set[0]
                {
                    return Err("a multiple-answer question needs 2 to 8 choices and at least one valid correct choice".into());
                }
                return Ok(());
            }
        }
        if !self.correct_choices.is_empty() {
            return Err("only a multiple-answer question lists several correct choices".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hotspot {
    pub id: u64,
    pub label: String,
    pub start: Time,
    pub end: Time,
    pub target: Time,
    /// x, y, width and height normalized to the contained video image.
    pub rect: [f64; 4],
}

impl Training {
    pub fn is_default(&self) -> bool {
        self.pass_percent == 80 && self.questions.is_empty() && self.hotspots.is_empty()
    }

    /// Whether a question uses a type other than single choice or a weight other
    /// than 1 (format 49).
    pub fn uses_question_types_or_weights(&self) -> bool {
        self.questions.iter().any(Question::uses_type_or_weight)
    }

    /// Allocates in this metadata's own namespace. Does not mutate the draft or
    /// require unrelated in-progress text fields to be valid.
    pub fn next_id(&self) -> Result<u64, String> {
        let used: HashSet<u64> = self
            .questions
            .iter()
            .map(|q| q.id)
            .chain(self.hotspots.iter().map(|h| h.id))
            .collect();
        if let Some(next) = used.iter().copied().max().unwrap_or(0).checked_add(1) {
            return Ok(next);
        }
        let mut next = 1_u64;
        while used.contains(&next) {
            next = next
                .checked_add(1)
                .ok_or_else(|| "training identity space is exhausted".to_owned())?;
        }
        Ok(next)
    }

    /// Validates saved shape/content, deliberately independent of content length.
    pub fn validate(&self) -> Result<(), String> {
        if self.pass_percent > 100 {
            return Err("training pass percentage must be between 0 and 100".into());
        }
        if self.questions.len() > MAX_QUESTIONS || self.hotspots.len() > MAX_HOTSPOTS {
            return Err("training exceeds 256 questions or 256 hotspots".into());
        }
        let mut ids = HashSet::new();
        let mut text_bytes = 0_usize;
        for question in &self.questions {
            validate_id(question.id, &mut ids)?;
            if question.time < Time::ZERO {
                return Err("question time must not be negative".into());
            }
            question.validate_answer_key()?;
            validate_text(&question.prompt, true, &mut text_bytes)?;
            for choice in &question.choices {
                validate_text(choice, true, &mut text_bytes)?;
            }
            validate_text(&question.correct_feedback, false, &mut text_bytes)?;
            validate_text(&question.incorrect_feedback, false, &mut text_bytes)?;
        }
        for hotspot in &self.hotspots {
            validate_id(hotspot.id, &mut ids)?;
            validate_text(&hotspot.label, true, &mut text_bytes)?;
            if hotspot.start < Time::ZERO
                || hotspot.end <= hotspot.start
                || hotspot.target < Time::ZERO
            {
                return Err("a hotspot needs a nonnegative, positive interval and target".into());
            }
            let [x, y, width, height] = hotspot.rect;
            if !hotspot.rect.iter().all(|v| v.is_finite())
                || !(0.0..1.0).contains(&x)
                || !(0.0..1.0).contains(&y)
                || width <= 0.0
                || height <= 0.0
                || x + width > 1.0
                || y + height > 1.0
            {
                return Err("a hotspot rectangle must fit inside the video image".into());
            }
        }
        Ok(())
    }

    /// Additional HTML admission against the current whole composition. Export
    /// range selection/rebasing is separate; a question or seek target at end is
    /// outside, while a hotspot interval may end exactly at the content endpoint.
    pub fn validate_for_duration(&self, duration: Time) -> Result<(), String> {
        self.validate()?;
        if duration < Time::ZERO {
            return Err("training content duration must not be negative".into());
        }
        if self.questions.iter().any(|q| q.time >= duration)
            || self
                .hotspots
                .iter()
                .any(|h| h.end > duration || h.target >= duration)
        {
            return Err(
                "training times exceed the current content; correct them before export".into(),
            );
        }
        Ok(())
    }
}

fn validate_id(id: u64, ids: &mut HashSet<u64>) -> Result<(), String> {
    if id == 0 || !ids.insert(id) {
        return Err("training identities must be positive and unique across all items".into());
    }
    Ok(())
}

fn validate_text(text: &str, required: bool, total: &mut usize) -> Result<(), String> {
    if text.len() > MAX_TEXT_BYTES || (required && text.trim().is_empty()) {
        return Err(
            "training text must be nonempty where required and at most 8192 UTF-8 bytes".into(),
        );
    }
    *total = total
        .checked_add(text.len())
        .filter(|sum| *sum <= MAX_TOTAL_TEXT_BYTES)
        .ok_or_else(|| "training text exceeds the 1 MiB combined limit".to_owned())?;
    Ok(())
}

#[cfg(test)]
mod quiz_format_tests;
#[cfg(test)]
mod tests;
