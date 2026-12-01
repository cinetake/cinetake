//! One shared, nonblocking explanation for static subtitle output paths.

use ct_engine::captions::CaptionExport;
use ct_engine::export::ExportJob;
use ct_model::{
    Project,
    captions::{CaptionFormat, CaptionTrack},
};

pub(crate) const KEY: &str = "cap-animation-static-output";

pub(crate) fn for_export(project: &Project, job: &ExportJob) -> bool {
    matches!(job.captions, CaptionExport::Soft | CaptionExport::Ass)
        && ct_engine::captions::static_output_omits_animation(project, job.range)
}

fn for_file(track: &CaptionTrack) -> bool {
    track
        .cues
        .iter()
        .any(ct_model::captions::Caption::has_visual_animation)
}

/// The file picker and tests share the actual writer. The informational notice
/// follows successful writing; errors retain the existing error notification.
pub(crate) fn export_file(
    app: &mut crate::app::EditorApp,
    format: CaptionFormat,
    path: &std::path::Path,
) {
    // Grouped cues live in nested group timelines, and an open group shows its
    // local clock. The file always holds every output cue at root time.
    let (text, animated) = {
        let track = ct_engine::captions::file_track(app.root_project());
        (track.export(format), for_file(&track))
    };
    match std::fs::write(path, text) {
        Ok(()) if animated => app.notify(ct_i18n::tr(KEY), false),
        Ok(()) => {}
        Err(error) => app.notify(
            format!("{}: {error}", ct_i18n::tr("cap-export-error")),
            true,
        ),
    }
}

#[cfg(test)]
mod tests;
