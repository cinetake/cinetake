//! Literal saved question input; current-project capacity/identity stays in core.
use super::{I64, MAX_TRAINING_CHOICES, MAX_TRAINING_QUESTION_TEXT_BYTES, U64};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrainingQuestionInput {
    pub id: U64,
    pub time: I64,
    pub prompt: String,
    pub choices: Vec<String>,
    pub correct: u8,
    pub correct_feedback: String,
    pub incorrect_feedback: String,
}

pub(in crate::automation) fn valid_training_question_input(
    question: &TrainingQuestionInput,
) -> bool {
    fn text(value: &str, required: bool) -> bool {
        value.len() <= MAX_TRAINING_QUESTION_TEXT_BYTES
            && !value.contains('\0')
            && (!required || !value.trim().is_empty())
    }
    question.id.0 != 0
        && question.time.0 >= 0
        && (2..=MAX_TRAINING_CHOICES).contains(&question.choices.len())
        && usize::from(question.correct) < question.choices.len()
        && text(&question.prompt, true)
        && question.choices.iter().all(|choice| text(choice, true))
        && text(&question.correct_feedback, false)
        && text(&question.incorrect_feedback, false)
}

#[cfg(test)]
mod tests {
    use crate::automation::protocol::*;
    use serde_json::json;

    fn request(edit: Edit) -> Request {
        Request {
            version: API_VERSION,
            sequence: U64(1),
            document: None,
            command: Command::EditBatch {
                operations: vec![edit],
            },
        }
    }

    #[test]
    fn training_question_wire_requires_complete_literal_input_and_exact_model_text_bounds() {
        assert_eq!(MAX_TRAINING_QUESTION_TEXT_BYTES, 8192);
        assert_eq!(MAX_TRAINING_TEXT_BYTES, 512);
        let question = json!({"id":"1","time":"9223372036854775807","prompt":" Literal <b>question</b>\nÄ ","choices":[" A ","B"],"correct":1,"correct_feedback":"","incorrect_feedback":" Try again "});
        let input: TrainingQuestionInput = serde_json::from_value(question.clone()).unwrap();
        assert_eq!(serde_json::to_value(&input).unwrap(), question);
        assert!(valid_training_question_input(&input));
        let wire = json!({"edit":"upsert_training_question","question":question});
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
        assert!(request(edit).validate().is_ok());
        let mut boundary = question.clone();
        boundary["prompt"] = json!("é".repeat(4096));
        boundary["correct_feedback"] = json!("x".repeat(8192));
        assert!(valid_training_question_input(
            &serde_json::from_value(boundary).unwrap()
        ));
        for (field, value) in [
            ("id", json!("0")),
            ("time", json!("-1")),
            ("prompt", json!(" \n\t")),
            ("prompt", json!("é".repeat(4096) + "x")),
            ("choices", json!(["a"])),
            ("choices", json!(["a", " "])),
            ("choices", json!(vec!["a"; 9])),
            ("correct", json!(2)),
            ("correct_feedback", json!("a\0b")),
            ("incorrect_feedback", json!("x".repeat(8193))),
        ] {
            let mut invalid = question.clone();
            invalid[field] = value;
            assert_eq!(
                request(
                    serde_json::from_value(
                        json!({"edit":"upsert_training_question","question":invalid})
                    )
                    .unwrap()
                )
                .validate()
                .unwrap_err()
                .code,
                Code::InvalidEdit
            );
        }
        for field in question.as_object().unwrap().keys() {
            let mut missing = question.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<TrainingQuestionInput>(missing).is_err());
        }
        for (field, value) in [
            ("id", json!(1)),
            ("id", json!("01")),
            ("time", json!(0)),
            ("correct", json!("1")),
            ("correct", json!(1.0)),
            ("correct", json!(256)),
            ("source", json!("unused")),
        ] {
            let mut bad = question.clone();
            bad[field] = value;
            assert!(serde_json::from_value::<TrainingQuestionInput>(bad).is_err());
        }
        assert!(
            serde_json::from_value::<Edit>(
                json!({"edit":"upsert_training_question","question":"1"})
            )
            .is_err()
        );
        assert!(
            serde_json::from_value::<Edit>(
                json!({"edit":"remove_training_question","question":question})
            )
            .is_err()
        );
        assert_eq!(
            request(Edit::RemoveTrainingQuestion { question: U64(0) })
                .validate()
                .unwrap_err()
                .code,
            Code::InvalidEdit
        );
        assert!(
            request(Edit::RemoveTrainingQuestion { question: U64(1) })
                .validate()
                .is_ok()
        );
        for result in [
            EditResult::UpsertTrainingQuestion { question: U64(1) },
            EditResult::RemoveTrainingQuestion { question: U64(1) },
        ] {
            assert_eq!(
                serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap())
                    .unwrap(),
                result
            );
        }
        for tag in [
            "upsert_training_question",
            "remove_training_question",
            "set_training_pass_percent",
            "update_caption_text",
        ] {
            assert!(
                Capabilities::default()
                    .batch_edits
                    .iter()
                    .any(|edit| edit == tag)
            );
        }
    }
}
