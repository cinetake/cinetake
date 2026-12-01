//! Root-clock training metadata, clipped once for the exported video range.
use super::*;
use ct_i18n::Translator;
use ct_model::{
    Time,
    training::{Hotspot, Question, QuestionKind},
};

pub(super) struct QuestionView<'a> {
    pub source: &'a Question,
    pub time: f64,
}

pub(super) struct HotspotView<'a> {
    pub source: &'a Hotspot,
    pub start: f64,
    pub end: f64,
    pub target: f64,
}

pub(super) struct TrainingView<'a> {
    pub enabled: bool,
    pub pass_percent: u8,
    pub questions: Vec<QuestionView<'a>>,
    pub hotspots: Vec<HotspotView<'a>>,
}

pub(super) fn collect(project: &Project, range: (Time, Time)) -> Result<TrainingView<'_>> {
    let training = &project.training;
    let mut view = TrainingView {
        enabled: !training.is_default(),
        pass_percent: training.pass_percent,
        questions: Vec::new(),
        hotspots: Vec::new(),
    };
    if !view.enabled {
        return Ok(view);
    }
    let content_end = project
        .timeline
        .checked_end()
        .ok_or(HtmlError::TrainingInvalid)?;
    training
        .validate_for_duration(content_end)
        .map_err(|_| HtmlError::TrainingInvalid)?;
    let (start, end) = range;
    if start < Time::ZERO || end <= start {
        return Err(HtmlError::TrainingTime);
    }
    let duration = (end - start).as_seconds();
    if !duration.is_finite() || duration <= 0.0 {
        return Err(HtmlError::TrainingTime);
    }
    let point = |time: Time| -> Result<f64> {
        let value = (time - start).as_seconds();
        if !value.is_finite() || value < 0.0 || value >= duration {
            return Err(HtmlError::TrainingTime);
        }
        Ok(value)
    };
    for question in &training.questions {
        if question.time >= start && question.time < end {
            view.questions.push(QuestionView {
                source: question,
                time: point(question.time)?,
            });
        }
    }
    // Stable tie order by ID, independent of list reordering in authoring.
    view.questions
        .sort_by_key(|item| (item.source.time, item.source.id));
    for hotspot in &training.hotspots {
        let clipped_start = hotspot.start.max(start);
        let clipped_end = hotspot.end.min(end);
        if clipped_end <= clipped_start {
            continue;
        }
        if hotspot.target < start || hotspot.target >= end {
            return Err(HtmlError::TrainingRange);
        }
        let from = point(clipped_start)?;
        let to = (clipped_end - start).as_seconds();
        if !to.is_finite() || to <= from || to > duration {
            return Err(HtmlError::TrainingTime);
        }
        view.hotspots.push(HotspotView {
            source: hotspot,
            start: from,
            end: to,
            target: point(hotspot.target)?,
        });
    }
    view.hotspots
        .sort_by_key(|item| (item.source.start, item.source.id));
    Ok(view)
}

/// Opens a question's template entry. Single-choice questions worth one point keep
/// their original markup; the type and weight appear only when used.
pub(super) fn question_attributes(question: &Question, time: f64) -> String {
    let mut out = format!(
        "<article data-question-id=\"{}\" data-question-time=\"{time}\" data-correct=\"",
        question.id
    );
    let correct: Vec<String> = question
        .correct_set()
        .iter()
        .map(ToString::to_string)
        .collect();
    out.push_str(&correct.join(" "));
    out.push('"');
    match question.kind {
        QuestionKind::SingleChoice => {}
        QuestionKind::MultipleAnswers => out.push_str(" data-kind=\"multiple\""),
        QuestionKind::TrueFalse => out.push_str(" data-kind=\"true-false\""),
    }
    if question.weight != 1 {
        out.push_str(&format!(" data-weight=\"{}\"", question.weight));
    }
    out.push_str("><p class=\"question-prompt\">");
    out
}

fn label(html: &mut String, translator: &Translator, id: &str) -> Result<()> {
    document::escape(html, &translator.format(id, None))
}

pub(super) fn overlay(html: &mut String, view: &TrainingView<'_>) -> Result<()> {
    document::append(html, "<div id=\"hotspot-overlay\">")?;
    for item in &view.hotspots {
        let hotspot = item.source;
        let [x, y, width, height] = hotspot.rect;
        document::append(
            html,
            &format!(
                "<button type=\"button\" hidden data-hotspot-id=\"{}\" data-hotspot-start=\"{}\" data-hotspot-end=\"{}\" data-hotspot-target=\"{}\" data-x=\"{x}\" data-y=\"{y}\" data-width=\"{width}\" data-height=\"{height}\">",
                hotspot.id, item.start, item.end, item.target,
            ),
        )?;
        document::escape(html, &hotspot.label)?;
        document::append(html, "</button>")?;
    }
    document::append(html, "</div>")
}

pub(super) fn append(
    html: &mut String,
    view: &TrainingView<'_>,
    tr: &Translator,
    is_scorm: bool,
) -> Result<()> {
    if !view.enabled {
        return Ok(());
    }
    document::append(
        html,
        &format!(
            "<section id=\"training\" data-pass-percent=\"{}\" aria-labelledby=\"training-heading\"><h2 id=\"training-heading\">",
            view.pass_percent
        ),
    )?;
    label(html, tr, "html-player-training")?;
    document::append(html, "</h2><p>")?;
    label(
        html,
        tr,
        if is_scorm {
            "html-scorm-training-help"
        } else {
            "html-player-training-usage"
        },
    )?;
    document::append(html, "</p><noscript><p>")?;
    label(html, tr, "html-player-training-unavailable")?;
    document::append(html, "</p></noscript><template id=\"training-data\">")?;
    for item in &view.questions {
        let question = item.source;
        document::append(html, &question_attributes(question, item.time))?;
        document::escape(html, &question.prompt)?;
        document::append(html, "</p><ol class=\"question-choices\">")?;
        if question.kind == QuestionKind::TrueFalse {
            // The type fixes both options; they follow the export language.
            for key in ["html-player-true", "html-player-false"] {
                document::append(html, "<li>")?;
                label(html, tr, key)?;
                document::append(html, "</li>")?;
            }
        } else {
            for choice in &question.choices {
                document::append(html, "<li>")?;
                document::escape(html, choice)?;
                document::append(html, "</li>")?;
            }
        }
        document::append(html, "</ol><p class=\"feedback-correct\">")?;
        document::escape(html, &question.correct_feedback)?;
        document::append(html, "</p><p class=\"feedback-incorrect\">")?;
        document::escape(html, &question.incorrect_feedback)?;
        document::append(html, "</p></article>")?;
    }
    for (name, key) in [
        ("correct", "html-player-correct"),
        ("incorrect", "html-player-incorrect"),
        ("unanswered", "html-player-unanswered"),
        ("answered", "html-player-answered"),
        ("completed", "html-player-completed"),
        ("incomplete", "html-player-incomplete"),
        ("passed", "html-player-passed"),
        ("failed", "html-player-failed"),
        ("select", "html-player-select-answer"),
    ]
    .into_iter()
    .chain(
        view.questions
            .iter()
            .any(|item| item.source.kind == QuestionKind::MultipleAnswers)
            .then_some(("select-all", "html-player-select-all")),
    ) {
        document::append(html, &format!("<span data-training-label=\"{name}\">"))?;
        label(html, tr, key)?;
        document::append(html, "</span>")?;
    }
    document::append(html, "</template>")?;
    if !view.questions.is_empty() {
        document::append(
            html,
            "<section aria-labelledby=\"questions-heading\"><h3 id=\"questions-heading\">",
        )?;
        label(html, tr, "html-player-questions")?;
        document::append(html, "</h3><ol id=\"question-list\">")?;
        for item in &view.questions {
            let id = item.source.id;
            document::append(
                html,
                &format!(
                    "<li><button type=\"button\" data-open-question=\"{id}\" aria-describedby=\"question-state-{id}\">"
                ),
            )?;
            document::escape(html, &item.source.prompt)?;
            document::append(
                html,
                &format!("</button> <span id=\"question-state-{id}\">"),
            )?;
            label(html, tr, "html-player-unanswered")?;
            document::append(html, "</span></li>")?;
        }
        document::append(html, "</ol></section>")?;
    }
    document::append(
        html,
        "<section id=\"question-panel\" hidden aria-labelledby=\"question-prompt\" tabindex=\"-1\"><form id=\"question-form\"><fieldset><legend id=\"question-prompt\"></legend><div id=\"question-choices\"></div></fieldset><p id=\"question-feedback\" role=\"status\" aria-live=\"polite\"></p><button id=\"training-submit\" type=\"submit\">",
    )?;
    label(html, tr, "html-player-submit-answer")?;
    document::append(
        html,
        "</button> <button id=\"training-continue\" type=\"button\">",
    )?;
    label(html, tr, "html-player-continue-video")?;
    document::append(html, "</button></form></section>")?;
    if !view.hotspots.is_empty() {
        document::append(
            html,
            "<nav aria-labelledby=\"hotspots-heading\"><h3 id=\"hotspots-heading\">",
        )?;
        label(html, tr, "html-player-navigation")?;
        document::append(html, "</h3><ul id=\"hotspot-list\">")?;
        for item in &view.hotspots {
            document::append(
                html,
                &format!(
                    "<li hidden><button type=\"button\" data-hotspot-link=\"{}\">",
                    item.source.id
                ),
            )?;
            document::escape(html, &item.source.label)?;
            document::append(html, "</button></li>")?;
        }
        document::append(html, "</ul><p id=\"hotspots-empty\">")?;
        label(html, tr, "html-player-no-hotspots")?;
        document::append(html, "</p></nav>")?;
    }
    document::append(
        html,
        "<div id=\"training-status\" role=\"status\" aria-live=\"polite\">",
    )?;
    if !view.questions.is_empty() {
        document::append(html, "<p><span id=\"training-progress-label\">")?;
        label(html, tr, "html-player-answer-progress")?;
        document::append(
            html,
            "</span>: <span id=\"training-progress\" aria-labelledby=\"training-progress-label\"></span></p><p><span id=\"training-score-label\">",
        )?;
        label(html, tr, "html-player-score")?;
        document::append(
            html,
            "</span>: <span id=\"training-score\" aria-labelledby=\"training-score-label\"></span> <span id=\"training-pass\"></span></p>",
        )?;
    }
    document::append(html, "<p id=\"training-completion\">")?;
    label(html, tr, "html-player-incomplete")?;
    document::append(
        html,
        "</p></div><button id=\"training-restart\" type=\"button\">",
    )?;
    label(html, tr, "html-player-restart-attempt")?;
    document::append(html, "</button></section>")
}
