//! The window of the project import: its controls, its status, and its report.
//!
//! The report is first a list of what is said ([`Said`]), independent of the
//! language, and only then text. Codes and pointers are shown as they are; what the
//! package says is shown as text of the package, never as text of the editor.
//!
//! An issue of a report is said in the person's language: its code and pointer,
//! a sentence for what the code means ([`sentence`]), and what the issue names of
//! the package or of the system ([`Issue::values`]). The reader's own English
//! message, which says more than the sentence, goes to the log. Two things an
//! admission report says are not shown: that media-level checks are not performed
//! (PRF-010, and the list of checks not performed), which is true of the manifest
//! stage and untrue of this window, whose import checks every medium next.

use super::{
    Issue, Report, Severity,
    adapter::{Note, NoteKind},
    controller::{self, Review, Shown, State},
    import::{Line, LineKind},
    job::Stage,
};
use crate::ui::direction::ShowMirrored as _;
use crate::{EditorApp, scene_package::shotlist::display_text};
use ct_i18n::tr;
use egui::{Button, Label, ScrollArea};
use std::path::PathBuf;

/// Every message of the editor this window can show, for the check that each
/// language has them.
#[cfg(test)]
pub(super) const MESSAGES: [&str; 72] = [
    "project-import-filter",
    "project-import-issue-json",
    "project-import-issue-sch-001",
    "project-import-issue-sch-002",
    "project-import-issue-sch-003",
    "project-import-issue-ver-001",
    "project-import-issue-ver-002",
    "project-import-issue-sem",
    "project-import-issue-sem-note",
    "project-import-issue-sem-016",
    "project-import-issue-sem-020",
    "project-import-issue-sem-022",
    "project-import-issue-sem-033",
    "project-import-issue-rdr-001",
    "project-import-issue-rdr-002",
    "project-import-issue-rdr-003",
    "project-import-issue-prf-001",
    "project-import-issue-prf-002",
    "project-import-issue-prf-011-font",
    "project-import-issue-prf-011-words",
    "project-import-issue-prf-011-scenes",
    "project-import-issue-prf-011-shots",
    "project-import-issue-prf-011-tail",
    "project-import-issue-zip",
    "project-import-issue-zip-07",
    "project-import-issue-med",
    "project-import-issue-med-004",
    "project-import-issue-med-008",
    "project-import-issue-med-013",
    "project-import-issue-sbx-001",
    "project-import-issue-sbx-002",
    "project-import-issue-sbx-003",
    "project-import-issue-sbx-004",
    "project-import-issue-sbx-005",
    "project-import-issue-sbx-006",
    "project-import-issue-sbx-007",
    "project-import-issue-io-read",
    "project-import-issue-io-010",
    "project-import-issue-io-011",
    "project-import-issue-io-012",
    "project-import-issue-limit",
    "project-import-issue-cancelled",
    "project-import-title",
    "project-import-note",
    "project-import-destination",
    "project-import-name",
    "project-import-folder",
    "project-import-start",
    "project-import-open",
    "project-import-idle",
    "project-import-reading",
    "project-import-ready",
    "project-import-refused",
    "project-import-failed",
    "project-import-done",
    "project-import-stage-staging",
    "project-import-stage-media",
    "project-import-stage-copies",
    "project-import-stage-project",
    "project-import-stage-publishing",
    "project-import-accepted",
    "project-import-line-approximation",
    "project-import-line-discarded",
    "project-import-line-ignored",
    "project-import-line-synthetic",
    "project-import-line-unreviewed",
    "project-import-note-sound-fades",
    "project-import-note-muted-items",
    "project-import-note-caption-language",
    "project-import-note-caption-placement",
    "project-import-media-report",
    "project-import-left-behind",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tone {
    Plain,
    Warning,
    Error,
}

/// One line of the report, before it is put into words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Said {
    /// A sentence of the editor, by its message.
    Message(&'static str),
    /// A sentence of the editor about something the package names: a feature, a
    /// medium, a member. `objects` are the package's names of what it concerns.
    About {
        message: &'static str,
        subject: Option<String>,
        objects: Vec<String>,
    },
    /// An issue of a report: its code and pointer as the report has them, the
    /// sentence for its code by its message, and what the issue names.
    Issue {
        code: String,
        pointer: String,
        sentence: &'static str,
        values: Vec<String>,
    },
    /// Something of a run that could not be removed.
    Left(PathBuf),
}

/// The message that says what the import is doing or waiting for.
pub(super) fn status(review: &Review) -> &'static str {
    let shown = *review.progress.lock().unwrap();
    match (&review.state, shown) {
        (State::Idle, _) => "project-import-idle",
        (State::Reading, _) => "project-import-reading",
        (State::Refused(_), _) => "project-import-refused",
        (State::Ready { .. }, _) => "project-import-ready",
        (State::Importing, Some(Shown::Importing(progress))) => match progress.stage {
            Stage::Staging => "project-import-stage-staging",
            Stage::Media => "project-import-stage-media",
            Stage::Copies => "project-import-stage-copies",
            Stage::Project => "project-import-stage-project",
            Stage::Publishing => "project-import-stage-publishing",
        },
        (State::Importing, _) => "project-import-stage-staging",
        (State::Failed { .. }, _) => "project-import-failed",
        (State::Done(_), _) => "project-import-done",
    }
}

/// A length of time as minutes and seconds.
pub(super) fn clock(elapsed: std::time::Duration) -> String {
    let seconds = elapsed.as_secs();
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn status_text(review: &Review) -> String {
    let shown = *review.progress.lock().unwrap();
    match (&review.state, shown) {
        (State::Reading, Some(Shown::Reading(progress))) => format!(
            "{} {}",
            tr("project-import-reading"),
            ct_i18n::tr!(
                "shotlist-progress",
                files = i64::from(progress.files_done),
                total = i64::from(progress.files_total),
                bytes = progress.bytes_done.to_string(),
                all = progress.bytes_total.to_string()
            )
        ),
        (State::Done(done), _) => ct_i18n::tr!(
            "project-import-done",
            folder = display_text(&done.folder.display().to_string(), false)
        ),
        // The stage and how long the import has run. Only the staging knows how
        // far it is; the media check says nothing until it is done, so no share
        // is shown for it that would be a guess.
        (State::Importing, shown) => {
            let staged = match shown {
                Some(Shown::Importing(progress))
                    if progress.stage == Stage::Staging && progress.total > 0 =>
                {
                    format!(
                        " {} %",
                        progress.done.min(progress.total) * 100 / progress.total
                    )
                }
                _ => String::new(),
            };
            let elapsed = review.importing_for().map(clock).unwrap_or_default();
            format!("{}{staged} · {elapsed}", tr(status(review)))
        }
        _ => tr(status(review)),
    }
}

/// The report of the window, in the order it is shown: what admission says, the
/// lines of the import report in the plan's fixed order (approximations, what is
/// not imported, ignored extension data, synthetic media, values nobody reviewed),
/// then what the editor wrote in its own terms and what the media check adds.
pub(super) fn lines(review: &Review) -> Vec<(Tone, Said)> {
    let mut shown = Vec::new();
    match &review.state {
        State::Idle | State::Reading | State::Importing => {}
        State::Refused(report) => issues(report, &mut shown),
        State::Ready { admitted, lines } => {
            shown.push((Tone::Plain, Said::Message("project-import-accepted")));
            issues(&admitted.manifest.report, &mut shown);
            planned(lines, &mut shown);
            if let Some(problem) = &review.problem {
                issues(problem, &mut shown);
            }
        }
        State::Failed {
            report,
            left_behind,
        } => {
            issues(report, &mut shown);
            left(left_behind, &mut shown);
        }
        State::Done(done) => {
            planned(&done.lines, &mut shown);
            for note in &done.notes {
                shown.push((Tone::Plain, noted(note)));
            }
            if !done.media.issues.is_empty() {
                shown.push((Tone::Plain, Said::Message("project-import-media-report")));
                issues(&done.media, &mut shown);
            }
            left(&done.left_behind, &mut shown);
        }
    }
    shown
}

/// The message that says what an issue's code means. Codes that mean the same to
/// the person who imports share a sentence; the code beside it says which rule.
pub(super) fn sentence(issue: &Issue) -> &'static str {
    let failed = matches!(issue.severity, Severity::Error | Severity::Refusal);
    let code = issue.code.as_str();
    let family = code.split('-').next().unwrap_or_default();
    match (family, code) {
        ("JSON", _) => "project-import-issue-json",
        (_, "SCH-001") => "project-import-issue-sch-001",
        (_, "SCH-002") => "project-import-issue-sch-002",
        ("SCH", _) => "project-import-issue-sch-003",
        (_, "VER-002") => "project-import-issue-ver-002",
        ("VER", _) => "project-import-issue-ver-001",
        (_, "SEM-016") if !failed => "project-import-issue-sem-016",
        (_, "SEM-020") if !failed => "project-import-issue-sem-020",
        (_, "SEM-022") if !failed => "project-import-issue-sem-022",
        (_, "SEM-033") if !failed => "project-import-issue-sem-033",
        ("SEM", _) if failed => "project-import-issue-sem",
        ("SEM", _) => "project-import-issue-sem-note",
        (_, "RDR-001") => "project-import-issue-rdr-001",
        (_, "RDR-002") => "project-import-issue-rdr-002",
        ("RDR", _) => "project-import-issue-rdr-003",
        (_, "PRF-001") => "project-import-issue-prf-001",
        (_, "PRF-011") => match issue.pointer.as_str() {
            "/timeline/scenes" => "project-import-issue-prf-011-scenes",
            "/timeline/shots" => "project-import-issue-prf-011-shots",
            "/timeline/duration" => "project-import-issue-prf-011-tail",
            at if at.starts_with("/timeline/captionTracks/") => {
                "project-import-issue-prf-011-words"
            }
            _ => "project-import-issue-prf-011-font",
        },
        ("PRF", _) => "project-import-issue-prf-002",
        (_, "ZIP-070" | "ZIP-071" | "ZIP-072" | "ZIP-073") => "project-import-issue-zip-07",
        ("ZIP", _) => "project-import-issue-zip",
        (_, "MED-004") => "project-import-issue-med-004",
        (_, "MED-008") if !failed => "project-import-issue-med-008",
        (_, "MED-013") => "project-import-issue-med-013",
        ("MED", _) => "project-import-issue-med",
        (_, "SBX-002") => "project-import-issue-sbx-002",
        (_, "SBX-003") => "project-import-issue-sbx-003",
        (_, "SBX-004") => "project-import-issue-sbx-004",
        (_, "SBX-005") => "project-import-issue-sbx-005",
        (_, "SBX-006") => "project-import-issue-sbx-006",
        (_, "SBX-007") => "project-import-issue-sbx-007",
        ("SBX", _) => "project-import-issue-sbx-001",
        (_, "IO-010") => "project-import-issue-io-010",
        (_, "IO-011") => "project-import-issue-io-011",
        (_, "IO-012") => "project-import-issue-io-012",
        ("IO", _) => "project-import-issue-io-read",
        ("LIMIT", _) => "project-import-issue-limit",
        (_, "CANCELLED") => "project-import-issue-cancelled",
        // A code of a family this window has no words for: the rule it breaks.
        _ if failed => "project-import-issue-sem",
        _ => "project-import-issue-sem-note",
    }
}

fn issues(report: &Report, shown: &mut Vec<(Tone, Said)>) {
    for issue in &report.issues {
        // True of the manifest stage only: this import checks the media next.
        if issue.code == "PRF-010" {
            continue;
        }
        let tone = match issue.severity {
            Severity::Error | Severity::Refusal => Tone::Error,
            Severity::Warning => Tone::Warning,
            Severity::Info => Tone::Plain,
        };
        shown.push((
            tone,
            Said::Issue {
                code: issue.code.clone(),
                pointer: issue.pointer.clone(),
                sentence: sentence(issue),
                values: issue.values.clone(),
            },
        ));
    }
}

fn planned(lines: &[Line], shown: &mut Vec<(Tone, Said)>) {
    for line in lines {
        let (tone, message) = match line.kind {
            LineKind::Approximation => (Tone::Warning, "project-import-line-approximation"),
            LineKind::Discarded => (Tone::Warning, "project-import-line-discarded"),
            LineKind::Ignored => (Tone::Plain, "project-import-line-ignored"),
            LineKind::Synthetic => (Tone::Plain, "project-import-line-synthetic"),
            LineKind::Unreviewed => (Tone::Warning, "project-import-line-unreviewed"),
        };
        let said = Said::About {
            message,
            subject: Some(line.subject.clone()),
            objects: line.objects.clone(),
        };
        shown.push((tone, said));
    }
}

fn noted(note: &Note) -> Said {
    Said::About {
        message: match note.kind {
            NoteKind::SoundFades => "project-import-note-sound-fades",
            NoteKind::MutedItems => "project-import-note-muted-items",
            NoteKind::CaptionLanguage => "project-import-note-caption-language",
            NoteKind::CaptionPlacement => "project-import-note-caption-placement",
        },
        subject: None,
        objects: note.objects.clone(),
    }
}

fn left(paths: &[PathBuf], shown: &mut Vec<(Tone, Said)>) {
    for path in paths {
        shown.push((Tone::Error, Said::Left(path.clone())));
    }
}

/// A line in the language of the editor. What the package names follows the
/// editor's sentence in brackets, as the package wrote it.
fn text(said: &Said) -> String {
    match said {
        Said::Message(message) => tr(message),
        Said::About {
            message,
            subject,
            objects,
        } => {
            let sentence = match subject {
                Some(subject) => ct_i18n::tr!(*message, subject = display_text(subject, false)),
                None => tr(message),
            };
            if objects.is_empty() {
                sentence
            } else {
                format!("{sentence} ({})", display_text(&objects.join(", "), false))
            }
        }
        Said::Issue {
            code,
            pointer,
            sentence,
            values,
        } => {
            // The sentence may take up to two of the values itself (the space
            // needed and the space there is); the others follow it in brackets.
            let value = |at: usize| values.get(at).cloned().unwrap_or_default();
            let said = ct_i18n::tr!(*sentence, first = value(0), second = value(1));
            let named = *sentence == "project-import-issue-sbx-006" || values.is_empty();
            let head = [code.as_str(), pointer.as_str()]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            let line = if named {
                format!("{head}: {said}")
            } else {
                format!("{head}: {said} ({})", values.join(", "))
            };
            display_text(&line, true)
        }
        Said::Left(path) => ct_i18n::tr!(
            "project-import-left-behind",
            path = display_text(&path.display().to_string(), false)
        ),
    }
}

#[derive(Default)]
struct Actions {
    choose: bool,
    destination: bool,
    start: bool,
    open: bool,
    cancel: bool,
    close: bool,
}

pub fn show_window(app: &mut EditorApp, ctx: &egui::Context) {
    if !app.project_import.open {
        return;
    }
    let mut actions = Actions::default();
    let unopened = controller::unopened(app).is_some();
    let review = &mut app.project_import;
    let busy = review.is_busy();
    let ready = matches!(review.state, State::Ready { .. });
    let mut window_open = true;
    egui::Window::new(tr("project-import-title"))
        .id(egui::Id::new("project_import_window"))
        .open(&mut window_open)
        .default_width(620.0)
        .default_height(520.0)
        .max_width((ctx.content_rect().width() - 40.0).max(260.0))
        .max_height((ctx.content_rect().height() - 60.0).max(220.0))
        .show_mirrored(ctx, |ui| {
            ui.label(tr("project-import-note"));
            // The controls stay above a long report.
            ui.horizontal_wrapped(|ui| {
                actions.choose = ui
                    .add_enabled(!busy, Button::new(tr("shotlist-choose")))
                    .clicked();
                actions.destination = ui
                    .add_enabled(
                        !busy && ready,
                        Button::new(tr("project-import-destination")),
                    )
                    .clicked();
                let named = !review.name.trim().is_empty();
                actions.start = ui
                    .add_enabled(
                        !busy && ready && review.parent.is_some() && named,
                        Button::new(tr("project-import-start")),
                    )
                    .clicked();
                // The new project is not the open document: the person kept the one
                // that was open. The status line says where the project is.
                if unopened {
                    actions.open = ui.button(tr("project-import-open")).clicked();
                }
                actions.cancel = ui
                    .add_enabled(busy, Button::new(tr("dialog-cancel")))
                    .clicked();
                actions.close = ui.button(tr("batch-close")).clicked();
            });
            if let Some(path) = &review.path {
                let path = display_text(&path.display().to_string(), false);
                ui.add(Label::new(path).wrap().selectable(true));
            }
            if ready {
                ui.horizontal(|ui| {
                    ui.label(tr("project-import-name"));
                    ui.add_enabled(!busy, egui::TextEdit::singleline(&mut review.name));
                });
                if let Some(folder) = review.destination() {
                    let folder = display_text(&folder.display().to_string(), false);
                    ui.label(ct_i18n::tr!("project-import-folder", folder = folder));
                }
            }
            ui.horizontal(|ui| {
                if busy {
                    ui.spinner();
                }
                ui.add(Label::new(status_text(review)).wrap());
            });
            let report = lines(review);
            if !report.is_empty() {
                ui.separator();
                ui.strong(tr("shotlist-report"));
                ScrollArea::vertical()
                    .id_salt("project_import_report")
                    .show(ui, |ui| {
                        for (tone, said) in &report {
                            let color = match tone {
                                Tone::Error => ui.visuals().error_fg_color,
                                Tone::Warning => ui.visuals().warn_fg_color,
                                Tone::Plain => ui.visuals().text_color(),
                            };
                            let line = egui::RichText::new(text(said)).color(color);
                            ui.add(Label::new(line).wrap().selectable(true));
                        }
                        let diagnostics = match &review.state {
                            State::Refused(report) | State::Failed { report, .. } => Some(report),
                            State::Ready { .. } => review.problem.as_ref(),
                            _ => None,
                        };
                        if let Some(report) = diagnostics {
                            ui.collapsing(tr("align-audio-details"), |ui| {
                                for issue in &report.issues {
                                    if matches!(issue.severity, Severity::Refusal | Severity::Error)
                                    {
                                        ui.add(
                                            Label::new(format!(
                                                "{} {}: {}",
                                                issue.code,
                                                display_text(&issue.pointer, false),
                                                display_text(&issue.message, false)
                                            ))
                                            .wrap()
                                            .selectable(true),
                                        );
                                    }
                                }
                            });
                        }
                    });
            }
        });
    if !window_open || actions.close {
        controller::close(app);
        return;
    }
    if actions.cancel {
        controller::cancel(app);
    }
    if actions.choose
        && let Some(path) = rfd::FileDialog::new()
            .add_filter(tr("project-import-filter"), &["scenepkg"])
            .pick_file()
    {
        controller::select_path(app, ctx, path);
    }
    if actions.destination
        && let Some(parent) = rfd::FileDialog::new().pick_folder()
    {
        controller::choose_destination(app, parent);
    }
    if actions.start {
        controller::start(app, ctx);
    }
    if actions.open {
        controller::open_project(app);
    }
}

/// Every line of a report as the window words it, for the test that draws none.
#[cfg(test)]
pub(super) fn worded(review: &Review) -> Vec<String> {
    let mut all = vec![status_text(review)];
    all.extend(lines(review).iter().map(|(_, said)| text(said)));
    all
}
