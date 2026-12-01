//! A queue row delegates its complete HTML transaction to the shared publisher.
use super::*;
use crate::html_export::{self, HtmlError};

pub(super) enum Event {
    Notice,
    Marking(crate::export_marking::Outlook),
    Progress(DeliveryProgress),
}

pub(super) fn export_item(
    item: &Item,
    project: &Project,
    output: &Path,
    language: Language,
    cancel: &AtomicBool,
    event: &mut dyn FnMut(Event),
    export: &mut impl FnMut(
        &Project,
        &ExportJob,
        &AtomicBool,
        &mut dyn FnMut(Progress),
    ) -> Result<(), ExportError>,
) -> Result<Outcome, Failure> {
    let title = item
        .project
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy();
    let job = if item.delivery == Delivery::Scorm12 {
        html_export::build_scorm12_job(project, &item.options, output.to_owned(), &title, language)
    } else {
        html_export::build_job(project, &item.options, output.to_owned(), &title, language)
    }
    .map_err(failure)?;
    if cancel.load(Ordering::Relaxed) {
        return Ok(Outcome::Cancelled);
    }
    ct_engine::export::validate_visual_audio_sources(project)
        .map_err(|error| Failure::Export(crate::export_presets::localized_export_error(error)))?;
    // The descriptive Soft job retains the static-animation notice. Only the
    // publisher's private MP4 job disables native subtitles.
    let outlook = crate::export_marking::Outlook::of(project, job.render_job());
    if !outlook.said().is_empty() {
        event(Event::Marking(outlook));
    }
    if crate::caption_notices::for_export(project, job.render_job()) {
        event(Event::Notice);
    }
    let result = html_export::export_with_renderer(
        project,
        &job,
        cancel,
        &mut |progress| event(Event::Progress(progress)),
        |project, video, cancel, progress| {
            export(project, video, cancel, progress).map_err(|error| {
                if cancel.load(Ordering::Relaxed) || matches!(error, ExportError::Cancelled) {
                    HtmlError::Cancelled
                } else {
                    HtmlError::Render(crate::export_presets::localized_export_error(error))
                }
            })
        },
    );
    // Success means publication already completed. A later cancel request must
    // not misreport a published package as cancelled.
    match result {
        Ok(()) => Ok(Outcome::Completed),
        Err(HtmlError::Cancelled) => Ok(Outcome::Cancelled),
        Err(error) => Err(failure(error)),
    }
}

fn failure(error: HtmlError) -> Failure {
    match error {
        HtmlError::Validation(crate::export_presets::ValidationError::Exists(path)) => {
            Failure::OutputExists(path)
        }
        error => Failure::Export(error.localized()),
    }
}
