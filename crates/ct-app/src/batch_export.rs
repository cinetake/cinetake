//! Sequential project exports with independent results and atomic no-clobber output.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::export_delivery::{Delivery, Progress as DeliveryProgress};
use ct_engine::export::{ExportError, ExportJob, ExportKind, Progress};
use ct_i18n::Language;
use ct_model::Project;

use crate::export_presets::{ExportOptions, build_job, validate_destination};

#[derive(Clone, Debug)]
pub struct Item {
    pub delivery: Delivery,
    pub project: PathBuf,
    pub output: PathBuf,
    pub options: ExportOptions,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Project(String),
    MissingFile(PathBuf),
    OutputExists(PathBuf),
    DuplicateOutput(PathBuf),
    InvalidOutput(PathBuf),
    Io(String),
    Export(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Completed,
    Failed(Failure),
    Cancelled,
}

#[derive(Clone, Debug)]
pub enum Event {
    Started {
        index: usize,
    },
    Marking {
        index: usize,
        outlook: crate::export_marking::Outlook,
    },
    CaptionAnimationOmitted {
        index: usize,
    },
    Progress {
        index: usize,
        progress: DeliveryProgress,
    },
    Finished {
        index: usize,
        outcome: Outcome,
    },
}

/// Runs one export at a time. A failed project does not prevent later projects
/// from completing. Cancellation stops the current and all remaining projects.
/// Neither the user's editor document nor existing output files are changed.
pub fn run(items: &[Item], cancel: &AtomicBool, progress: impl FnMut(Event)) -> Vec<Outcome> {
    run_in_language(items, ct_i18n::language(), cancel, progress)
}

/// Runs one immutable queue request with labels captured before worker launch.
pub fn run_in_language(
    items: &[Item],
    language: Language,
    cancel: &AtomicBool,
    progress: impl FnMut(Event),
) -> Vec<Outcome> {
    run_with_device_in_language(
        items,
        language,
        cancel,
        progress,
        || ct_render::headless_device().map_err(|error| ExportError::Gpu(error.to_string())),
        |project, job, gpu, cancel, progress| {
            ct_engine::export::export(project, job, gpu, cancel, progress)
        },
    )
}

/// Shares one device, created on demand by `create`, between the queue's visual
/// exports. A GPU error or a panic can leave the device unusable (a lost device
/// or a driver reset fails at readback with `ExportError::Gpu`), so it is dropped
/// and the next project creates a new one. Other failures keep the device.
fn run_with_device_in_language<D>(
    items: &[Item],
    language: Language,
    cancel: &AtomicBool,
    progress: impl FnMut(Event),
    mut create: impl FnMut() -> Result<D, ExportError>,
    mut export: impl FnMut(
        &Project,
        &ExportJob,
        Option<&D>,
        &AtomicBool,
        &mut dyn FnMut(Progress),
    ) -> Result<(), ExportError>,
) -> Vec<Outcome> {
    let mut device = None;
    run_with_in_language(
        items,
        language,
        cancel,
        progress,
        |project, job, cancel, progress| {
            if !matches!(&job.kind, ExportKind::Audio(_)) && device.is_none() {
                device = Some(create()?);
            }
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                export(project, job, device.as_ref(), cancel, progress)
            }));
            let result = result.unwrap_or_else(|panic| {
                // The item itself fails in `run_with_in_language`.
                device = None;
                std::panic::resume_unwind(panic)
            });
            if matches!(result, Err(ExportError::Gpu(_))) {
                device = None;
            }
            result
        },
    )
}

#[cfg(test)]
fn run_with(
    items: &[Item],
    cancel: &AtomicBool,
    event: impl FnMut(Event),
    export: impl FnMut(
        &Project,
        &ExportJob,
        &AtomicBool,
        &mut dyn FnMut(Progress),
    ) -> Result<(), ExportError>,
) -> Vec<Outcome> {
    run_with_in_language(items, ct_i18n::language(), cancel, event, export)
}

fn io(error: std::io::Error) -> Failure {
    Failure::Io(error.to_string())
}

fn destinations(items: &[Item]) -> Vec<Result<PathBuf, Failure>> {
    let mut outputs: Vec<_> = items
        .iter()
        .map(|item| {
            if item
                .output
                .extension()
                .and_then(|x| x.to_str())
                .is_none_or(|extension| {
                    !extension.eq_ignore_ascii_case(item.delivery.extension(&item.options))
                })
            {
                return Err(Failure::InvalidOutput(item.output.clone()));
            }
            let name = item
                .output
                .file_name()
                .ok_or_else(|| Failure::InvalidOutput(item.output.clone()))?;
            let parent = item
                .output
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            let output = parent.canonicalize().map_err(io)?.join(name);
            match fs::symlink_metadata(&output) {
                Ok(_) => Err(Failure::OutputExists(output)),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(output),
                Err(error) => Err(io(error)),
            }
        })
        .collect();
    let mut seen = HashMap::new();
    for index in 0..outputs.len() {
        let Ok(path) = outputs[index].clone() else {
            continue;
        };
        // A portable queue must not collide on a case-insensitive filesystem.
        let key = path.to_string_lossy().to_lowercase();
        if let Some(previous) = seen.insert(key, index) {
            outputs[previous] = Err(Failure::DuplicateOutput(path.clone()));
            outputs[index] = Err(Failure::DuplicateOutput(path));
        }
    }
    outputs
}

fn load_project(path: &Path) -> Result<Project, Failure> {
    let mut project = Project::load(path).map_err(|e| Failure::Project(e.to_string()))?;
    project
        .validate_media_references()
        .map_err(Failure::Project)?;
    let mut missing = None;
    project.for_each_path_mut(|path| {
        if missing.is_none() && !path.as_os_str().is_empty() && !path.is_file() {
            missing = Some(path.clone());
        }
    });
    if let Some(path) = missing {
        return Err(Failure::MissingFile(path));
    }
    if project
        .media
        .iter()
        .any(|item| item.path.as_os_str().is_empty())
    {
        return Err(Failure::MissingFile(PathBuf::new()));
    }
    Ok(project)
}

fn run_with_in_language(
    items: &[Item],
    language: Language,
    cancel: &AtomicBool,
    mut event: impl FnMut(Event),
    mut export: impl FnMut(
        &Project,
        &ExportJob,
        &AtomicBool,
        &mut dyn FnMut(Progress),
    ) -> Result<(), ExportError>,
) -> Vec<Outcome> {
    let mut outcomes = Vec::with_capacity(items.len());
    let paths = destinations(items);
    let mut cancelled = false;
    for (index, (item, output)) in items.iter().zip(paths).enumerate() {
        let outcome = if cancelled || cancel.load(Ordering::Relaxed) {
            Outcome::Cancelled
        } else {
            event(Event::Started { index });
            // A panic fails only its own project: the remaining ones still run and
            // every row gets an outcome. Unwinding removes the item's staging file.
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                output.and_then(|output| {
                    export_item(
                        item,
                        &output,
                        language,
                        cancel,
                        index,
                        &mut event,
                        &mut export,
                    )
                })
            }))
            .unwrap_or_else(|_| {
                Err(Failure::Export(
                    ct_i18n::Translator::new(language).format("export-worker-failed", None),
                ))
            });
            match result {
                Ok(outcome) => outcome,
                Err(error) => Outcome::Failed(error),
            }
        };
        cancelled |= outcome == Outcome::Cancelled;
        event(Event::Finished {
            index,
            outcome: outcome.clone(),
        });
        outcomes.push(outcome);
    }
    outcomes
}

fn export_item(
    item: &Item,
    output: &Path,
    language: Language,
    cancel: &AtomicBool,
    index: usize,
    event: &mut dyn FnMut(Event),
    export: &mut impl FnMut(
        &Project,
        &ExportJob,
        &AtomicBool,
        &mut dyn FnMut(Progress),
    ) -> Result<(), ExportError>,
) -> Result<Outcome, Failure> {
    let project = load_project(&item.project)?;
    validate_destination(&project, Some(&item.project), output)
        .map_err(|error| Failure::Export(error.localized()))?;
    if item.delivery.is_web_package() {
        return html::export_item(
            item,
            &project,
            output,
            language,
            cancel,
            &mut |value| {
                event(match value {
                    html::Event::Marking(outlook) => Event::Marking { index, outlook },
                    html::Event::Notice => Event::CaptionAnimationOmitted { index },
                    html::Event::Progress(progress) => Event::Progress { index, progress },
                });
            },
            export,
        );
    }
    let mut job = build_job(&project, &item.options, output.to_owned())
        .map_err(|error| Failure::Export(error.localized()))?;
    if cancel.load(Ordering::Relaxed) {
        return Ok(Outcome::Cancelled);
    }
    if !matches!(job.kind, ExportKind::Audio(_)) {
        ct_engine::export::validate_visual_audio_sources(&project).map_err(|error| {
            Failure::Export(crate::export_presets::localized_export_error(error))
        })?;
    }
    // The extension determines the muxer and caption codec. Close the temporary
    // handle before FFmpeg opens the owned staging path for writing on Windows.
    let staging = tempfile::Builder::new()
        .prefix(".ct-export-")
        .suffix(&format!(".{}", item.options.extension()))
        .tempfile_in(output.parent().unwrap())
        .map_err(io)?
        .into_temp_path();
    job.path = staging.to_path_buf();
    let outlook = crate::export_marking::Outlook::of(&project, &job);
    if !outlook.said().is_empty() {
        event(Event::Marking { index, outlook });
    }
    if crate::caption_notices::for_export(&project, &job) {
        event(Event::CaptionAnimationOmitted { index });
    }
    let result = export(&project, &job, cancel, &mut |progress| {
        event(Event::Progress {
            index,
            progress: DeliveryProgress::Rendering(progress),
        })
    });
    if cancel.load(Ordering::Relaxed) || matches!(result, Err(ExportError::Cancelled)) {
        return Ok(Outcome::Cancelled);
    }
    result.map_err(|e| Failure::Export(e.to_string()))?;
    fs::OpenOptions::new()
        .write(true)
        .open(&staging)
        .map_err(io)?
        .sync_all()
        .map_err(io)?;
    if cancel.load(Ordering::Relaxed) {
        return Ok(Outcome::Cancelled);
    }
    staging.persist_noclobber(output).map_err(|error| {
        if error.error.kind() == std::io::ErrorKind::AlreadyExists {
            Failure::OutputExists(output.into())
        } else {
            io(error.error)
        }
    })?;
    Ok(Outcome::Completed)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod notice_tests;

#[cfg(test)]
mod audio_sources_tests;

#[cfg(test)]
mod html_tests;

mod html;
