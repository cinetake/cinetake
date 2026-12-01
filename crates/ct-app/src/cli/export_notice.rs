//! The CLI reports static caption loss once, independently of progress callbacks.

use ct_engine::export::{ExportJob, Progress};
use ct_model::Project;
use std::sync::atomic::AtomicBool;

pub(super) fn run(
    project: &Project,
    job: &ExportJob,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Progress),
    notice: impl FnOnce(String),
    export: impl FnOnce(
        &Project,
        &ExportJob,
        &AtomicBool,
        &mut dyn FnMut(Progress),
    ) -> Result<(), String>,
) -> Result<(), String> {
    if crate::caption_notices::for_export(project, job) {
        notice(ct_i18n::tr(crate::caption_notices::KEY));
    }
    export(project, job, cancel, progress)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export_presets::{ExportOptions, Format, build_job};
    use ct_engine::captions::CaptionExport;
    use ct_model::{Time, captions::CaptionFade};

    #[test]
    fn actual_cli_job_dispatch_reports_once_without_changing_progress_or_result() {
        let _settings = crate::app::tests::settings();
        let directory = tempfile::tempdir().unwrap();
        let mut project = Project::default();
        let id = project
            .timeline
            .captions
            .add(Time::ZERO, Time::from_seconds(1.0), "cue".into());
        project.timeline.captions.cue_mut(id).unwrap().fade =
            Some(CaptionFade::preset(Time::from_seconds(1.0)));
        for mode in CaptionExport::ALL {
            let options = ExportOptions {
                format: Format::MkvH264,
                captions: mode,
                hardware: false,
                ..Default::default()
            };
            let job = build_job(&project, &options, directory.path().join("out.mkv")).unwrap();
            let mut notices = Vec::new();
            let mut progress = Vec::new();
            let result = run(
                &project,
                &job,
                &AtomicBool::new(false),
                &mut |p| progress.push(p.done),
                |message| notices.push(message),
                |_, _, _, progress| {
                    for done in 0..5 {
                        progress(Progress {
                            done,
                            total: 4,
                            elapsed: std::time::Duration::ZERO,
                        });
                    }
                    Err("generated backend failure".into())
                },
            );
            assert_eq!(result, Err("generated backend failure".into()));
            assert_eq!(progress, [0, 1, 2, 3, 4]);
            let expected = if matches!(mode, CaptionExport::Soft | CaptionExport::Ass) {
                vec![ct_i18n::tr(crate::caption_notices::KEY)]
            } else {
                vec![]
            };
            assert_eq!(notices, expected);
        }
    }
}
