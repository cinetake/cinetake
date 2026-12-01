//! Explicit root-time training draft. Only Training is written at Apply.
use std::{collections::HashMap, path::PathBuf, sync::Arc};

use crate::{EditorApp, scoped_editor::EditorOwner};
use ct_i18n::tr;
use ct_model::{
    ClipId, EditError, Time,
    training::{Hotspot, Question, QuestionKind, Training},
};

mod panel;
pub use panel::show_window;
#[cfg(test)]
mod tests;

pub struct Review {
    pub(super) open: bool,
    pub(super) draft: Option<Training>,
    pub(super) selected: Option<Item>,
    pub(super) preview_time: Time,
    pub(super) stale: bool,
    pub(super) error: Option<String>,
    /// Choices kept while a draft question is true/false.
    pub(super) saved_choices: SavedChoicesById,
    stamp: Option<Stamp>,
    transition: Arc<()>,
}

impl Default for Review {
    fn default() -> Self {
        Self {
            open: false,
            draft: None,
            selected: None,
            preview_time: Time::ZERO,
            stale: false,
            error: None,
            saved_choices: SavedChoicesById::new(),
            stamp: None,
            transition: Arc::new(()),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Item {
    Question(usize),
    Hotspot(usize),
}

impl Review {
    pub fn is_open(&self) -> bool {
        self.open
    }
    pub fn is_stale(&self) -> bool {
        self.stale
    }
    pub fn draft(&self) -> Option<&Training> {
        self.draft.as_ref()
    }
}

struct Stamp {
    document: u64,
    path: Option<PathBuf>,
    owner: EditorOwner,
    epoch: u64,
    revision: u64,
    selection: Vec<ClipId>,
    transition: Arc<()>,
    original: Training,
    duration: Time,
    canvas: [u32; 2],
}

impl Stamp {
    fn capture(app: &EditorApp, transition: Arc<()>) -> Self {
        Self {
            document: app.doc.instance_id(),
            path: app.doc.path.clone(),
            owner: app.doc.editor.owner(),
            epoch: app.doc.editor.identity_epoch(),
            revision: app.doc.editor.revision(),
            selection: app.state.selection.clone(),
            transition,
            original: app.root_project().training.clone(),
            duration: app.root_project().timeline.end(),
            canvas: app.root_project().settings.canvas,
        }
    }
    fn current(&self, app: &EditorApp) -> bool {
        can_open(app)
            && self.document == app.doc.instance_id()
            && self.path == app.doc.path
            && self.owner == app.doc.editor.owner()
            && self.epoch == app.doc.editor.identity_epoch()
            && self.revision == app.doc.editor.revision()
            && self.selection == app.state.selection
            && Arc::ptr_eq(&self.transition, &app.training_review.transition)
            && self.original == app.root_project().training
            && self.duration == app.root_project().timeline.end()
            && self.canvas == app.root_project().settings.canvas
    }
}

pub fn can_open(app: &EditorApp) -> bool {
    app.doc.editor.path().is_empty()
        && !app.is_focused_scope_locked()
        // Global metadata: even a locked empty root track conservatively refuses editing.
        && app.root_project().timeline.tracks.iter().all(|track| !track.locked)
        && !app.has_open_live_edit() && !app.is_dragging_edit()
        && !app.is_recorder_open() && !app.is_placing_recording() && !app.is_placing_narration()
        && app.is_enabled(crate::actions::Action::AddMarker)
        && app.state.pending.is_none() && app.state.export_dialog.is_none()
        && app.state.export_run.is_none() && app.state.batch_export.is_none()
        && !app.state.project_package.is_busy() && !app.state.media_replace.is_open()
        && !app.state.image_sequence.is_open() && !app.state.project_theme.open
        && !app.state.project_format.is_open() && app.state.quick_layout.is_none()
        && app.state.track_settings.is_none() && app.state.caption_fade.is_none()
        && app.state.timeline.captions.typewriter_duration.is_none()
        && !app.state.show_preferences && !app.state.show_about
        && !app.state.fullscreen_preview.is_open() && !app.state.recorder_region.is_open()
        && !app.transcription_review.is_busy() && !app.alignment_review.is_busy()
        && !app.timed_layout_review.is_open() && !app.automation.is_busy()
}

pub fn open(app: &mut EditorApp) {
    if !can_open(app) {
        return;
    }
    let transition = Arc::new(());
    let stamp = Stamp::capture(app, Arc::clone(&transition));
    app.training_review = Review {
        open: true,
        draft: Some(stamp.original.clone()),
        preview_time: app.state.playhead,
        stamp: Some(stamp),
        transition,
        ..Default::default()
    };
}

pub fn close(app: &mut EditorApp) {
    app.training_review = Review::default();
}

pub fn selection_changed(app: &mut EditorApp) {
    let review = &mut app.training_review;
    review.transition = Arc::new(());
    if review.open {
        review.stale = true;
    }
}

pub fn update(app: &mut EditorApp) {
    if app
        .training_review
        .stamp
        .as_ref()
        .is_some_and(|stamp| !stamp.current(app))
    {
        app.training_review.stale = true;
    }
}

pub fn can_apply(app: &EditorApp) -> bool {
    let review = &app.training_review;
    review.open
        && !review.stale
        && review
            .stamp
            .as_ref()
            .is_some_and(|stamp| stamp.current(app))
        && review
            .draft
            .as_ref()
            .is_some_and(|draft| draft.validate().is_ok())
}

pub fn apply(app: &mut EditorApp) -> bool {
    update(app);
    if !can_apply(app) {
        return false;
    }
    let draft = app
        .training_review
        .draft
        .as_ref()
        .expect("checked draft")
        .clone();
    if draft == app.root_project().training {
        close(app);
        return true;
    }
    // Never complete somebody else's gesture; admission above already refuses it.
    app.finish_live_edit();
    if !can_apply(app) {
        app.training_review.stale = true;
        return false;
    }
    let expected = app
        .training_review
        .stamp
        .as_ref()
        .expect("checked stamp")
        .original
        .clone();
    let result = app
        .doc
        .editor
        .apply_root_edit(&tr("training-title"), |project| {
            if project.training != expected || draft.validate().is_err() {
                return Err(EditError::Nothing);
            }
            project.training = draft;
            Ok(())
        });
    if result.is_ok() {
        close(app);
        crate::transcription_review::source_changed(app);
        crate::alignment_review::source_changed(app);
        crate::timed_layout_review::selection_changed(app);
        true
    } else {
        app.training_review.error = Some(tr("training-stale"));
        false
    }
}

pub(super) fn add(review: &mut Review, question: bool, at: Time, duration: Time) {
    let Some(draft) = &mut review.draft else {
        return;
    };
    if at < Time::ZERO || at >= duration {
        return;
    }
    let id = match draft.next_id() {
        Ok(id) => id,
        Err(error) => {
            review.error = Some(error);
            return;
        }
    };
    if question && draft.questions.len() < 256 {
        draft.questions.push(Question {
            id,
            time: at,
            prompt: tr("training-new-question"),
            choices: vec![
                format!("{} 1", tr("training-choice")),
                format!("{} 2", tr("training-choice")),
            ],
            correct: 0,
            correct_feedback: String::new(),
            incorrect_feedback: String::new(),
            kind: QuestionKind::SingleChoice,
            correct_choices: Vec::new(),
            weight: 1,
        });
        review.selected = Some(Item::Question(draft.questions.len() - 1));
    } else if !question && draft.hotspots.len() < 256 {
        let end = Time(
            i64::try_from(
                (i128::from(at.ticks()) + i128::from(Time::from_seconds(2.0).ticks()))
                    .min(i128::from(duration.ticks())),
            )
            .expect("bounded end"),
        );
        draft.hotspots.push(Hotspot {
            id,
            label: tr("training-new-hotspot"),
            start: at,
            end,
            target: Time::ZERO,
            rect: [0.1, 0.1, 0.3, 0.2],
        });
        review.selected = Some(Item::Hotspot(draft.hotspots.len() - 1));
    }
    review.preview_time = at;
}

/// The choices and ascending answer key a draft question had before it became
/// true/false. Switching it back to another type before Apply restores them, so
/// an accidental type change does not discard typed choices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedChoices {
    choices: Vec<String>,
    correct: Vec<usize>,
}

/// Saved choices of the draft's true/false questions, by question ID.
pub type SavedChoicesById = HashMap<u64, SavedChoices>;

/// Changes a draft question's type, keeping as much of its answer key as the new
/// type can hold. True/false replaces the choices with the two fixed labels and
/// keeps the previous choices in `saved` until the question changes type again.
pub fn set_kind(question: &mut Question, kind: QuestionKind, saved: &mut SavedChoicesById) {
    if question.kind == kind {
        return;
    }
    // The ascending correct choices; empty when the key still needs an explicit choice.
    let mut key: Vec<usize> = match question.kind {
        QuestionKind::MultipleAnswers => question.correct_choices.clone(),
        QuestionKind::SingleChoice | QuestionKind::TrueFalse => Some(question.correct)
            .filter(|&choice| choice < question.choices.len())
            .into_iter()
            .collect(),
    };
    if question.kind == QuestionKind::TrueFalse
        && let Some(previous) = saved.remove(&question.id)
    {
        question.choices = previous.choices;
        key = previous.correct;
    }
    question.correct_choices.clear();
    let first = key.first().copied();
    match kind {
        QuestionKind::SingleChoice => question.correct = first.unwrap_or(usize::MAX),
        QuestionKind::MultipleAnswers => {
            question.correct = first.unwrap_or(usize::MAX);
            question.correct_choices = key;
        }
        QuestionKind::TrueFalse => {
            let choices = vec![tr("training-true"), tr("training-false")];
            let choices = std::mem::replace(&mut question.choices, choices);
            saved.insert(
                question.id,
                SavedChoices {
                    choices,
                    correct: key,
                },
            );
            question.correct = first.filter(|&choice| choice < 2).unwrap_or(0);
        }
    }
    question.kind = kind;
}

/// Marks or unmarks one correct choice of a multiple-answer draft question.
pub fn set_choice_correct(question: &mut Question, choice: usize, correct: bool) {
    if question.kind != QuestionKind::MultipleAnswers || choice >= question.choices.len() {
        return;
    }
    let set = &mut question.correct_choices;
    match (set.binary_search(&choice), correct) {
        (Err(at), true) => set.insert(at, choice),
        (Ok(at), false) => {
            set.remove(at);
        }
        _ => {}
    }
    question.correct = set.first().copied().unwrap_or(usize::MAX);
}

/// Removes one choice of a draft question. Removing a correct choice of a single
/// choice question demands another explicit choice; true/false keeps its two.
pub fn remove_choice(question: &mut Question, choice: usize) {
    if question.kind == QuestionKind::TrueFalse
        || choice >= question.choices.len()
        || question.choices.len() <= 2
    {
        return;
    }
    question.choices.remove(choice);
    if question.kind == QuestionKind::MultipleAnswers {
        question.correct_choices.retain(|&index| index != choice);
        for index in &mut question.correct_choices {
            if *index > choice {
                *index -= 1;
            }
        }
        question.correct = question
            .correct_choices
            .first()
            .copied()
            .unwrap_or(usize::MAX);
    } else if question.correct > choice && question.correct != usize::MAX {
        question.correct -= 1;
    } else if question.correct == choice {
        question.correct = usize::MAX;
    }
}
