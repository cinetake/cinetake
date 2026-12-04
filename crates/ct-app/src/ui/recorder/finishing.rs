//! Stop/discard ownership stays with the recording UI until one result is adopted.

use ct_capture::{Recorder, RecorderError, Recording, recovery::Session};
use ct_i18n::tr;
use egui::{Context, Ui};

use super::job::{Job, Work};
use super::{EditorApp, Phase, RecordedFiles, RecordingSession, RecordingState, show_in_capture};
use crate::automation::recording::Folder;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Operation {
    Stop,
    Discard,
}

pub(super) enum Completion {
    Stopped(Result<Box<Recording>, RecorderError>),
    Discarded(std::io::Result<()>),
    WorkerFailed,
}

pub(super) struct Pending {
    pub operation: Operation,
    job: Job,
    files: RecordedFiles,
    managed: bool,
    // Also protects an error result between worker completion and UI consumption.
    lease: Option<Session>,
}

impl Pending {
    pub fn recorder(
        recorder: Box<Recorder>,
        operation: Operation,
        folder: Option<Arc<Folder>>,
    ) -> Self {
        recorder.freeze_stop_boundary();
        let lease = recorder.recovery_lease();
        let files = RecordedFiles {
            video: recorder.output().to_owned(),
            cursor: recorder.cursor_path().to_owned(),
            webcam: recorder.webcam_output().map(std::path::Path::to_owned),
        };
        Self::with_work(
            operation,
            files,
            lease,
            Box::new(move || {
                let _folder = folder;
                match operation {
                    Operation::Stop => Completion::Stopped(recorder.stop().map(Box::new)),
                    Operation::Discard => Completion::Discarded(recorder.discard()),
                }
            }),
        )
    }

    fn with_work(
        operation: Operation,
        files: RecordedFiles,
        lease: Option<Session>,
        work: Work,
    ) -> Self {
        Self {
            operation,
            job: Job::new(work),
            files,
            managed: lease.is_some(),
            lease,
        }
    }
}

/// The native Stop/Discard route and synthetic UI tests use this same dispatcher.
pub(super) fn install(ctx: &Context, app: &mut EditorApp, mut session: RecordingSession) {
    let Phase::Finishing(pending) = &mut session.phase else {
        unreachable!()
    };
    pending.job.start(ctx);
    app.recording = Some(session);
}

/// Shared status widget for the recording bar and device-free accessibility checks.
pub fn status_panel(
    ui: &mut Ui,
    discarding: bool,
    error: Option<&str>,
) -> egui::InnerResponse<bool> {
    ui.scope(|ui| {
        // The capture-excluded bar is always dark, independently of the editor.
        *ui.visuals_mut() = egui::Visuals::dark();
        ui.visuals_mut().override_text_color = Some(egui::Color32::WHITE);
        crate::ui::direction::vertical(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spinner();
                ui.label(tr(if discarding {
                    "recorder-discarding"
                } else {
                    "recorder-finishing"
                }));
            });
            if let Some(error) = error {
                ui.label(ct_i18n::tr!(
                    "recorder-finalizer-start-failed",
                    error = error
                ));
                return ui.button(tr("recorder-finalizer-retry")).clicked();
            }
            false
        })
        .inner
    })
}

pub(super) fn show(ui: &mut Ui, app: &mut EditorApp) {
    let ctx = ui.ctx().clone();
    // Pause/Stop/Marker cannot affect a frozen boundary or a later recording.
    while global_hotkey::GlobalHotKeyEvent::receiver()
        .try_recv()
        .is_ok()
    {}
    let Some(session) = app.recording.as_mut() else {
        return;
    };
    let Phase::Finishing(pending) = &mut session.phase else {
        return;
    };
    let result = pending.job.poll();
    if result.is_none() {
        let content = egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(super::BAR_FILL).inner_margin(8))
            .show(ui, |ui| {
                if let Some(owner) = &session.approved_take {
                    ui.label(super::take_label(owner));
                }
                status_panel(
                    ui,
                    pending.operation == Operation::Discard,
                    pending.job.spawn_error.as_deref(),
                )
            });
        if content.inner.inner {
            pending.job.start(&ctx);
        }
        let height = (content.inner.response.rect.height() + 16.0)
            .ceil()
            .max(super::BAR_SIZE[1]);
        if height != session.bar_height {
            session.bar_height = height;
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                session.bar_width,
                height,
            )));
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        return;
    }
    let session = app.recording.take().expect("the finishing session exists");
    let Phase::Finishing(pending) = session.phase else {
        unreachable!()
    };
    let hwnd = session.restore.hwnd;
    super::restore_window(&ctx, session.restore);
    while global_hotkey::GlobalHotKeyEvent::receiver()
        .try_recv()
        .is_ok()
    {}
    show_in_capture(hwnd);
    // No producer remains: allow an error's recovery scan to acquire this lease.
    drop(pending.lease);
    let result = result.expect("checked above");
    if let Some(take) = &session.approved_take {
        take.set(match &result {
            Completion::Stopped(Ok(recording))
                if recording.session.is_some() && take.belongs_to(app) =>
            {
                RecordingState::Importing
            }
            Completion::Stopped(Ok(_) | Err(_)) if pending.managed => RecordingState::Recoverable,
            Completion::Discarded(Ok(())) => RecordingState::Cancelled,
            _ => RecordingState::Failed,
        });
    }
    match result {
        Completion::Stopped(Ok(recording)) => {
            if let Some(error) = recording.webcam_error {
                app.notify(
                    ct_i18n::tr!(
                        "recorder-webcam-failed",
                        error = super::webcam_error_text(&error)
                    ),
                    true,
                );
            }
            if recording.dropped_audio_frames > 0 {
                app.notify(
                    ct_i18n::tr!(
                        "recording-audio-dropped",
                        count = recording.dropped_audio_frames.min(i64::MAX as u64) as i64
                    ),
                    true,
                );
            }
            if let Some(published) = recording.session {
                if let Some(take) = session.approved_take {
                    if take.belongs_to(app) {
                        app.import_managed_take(published, Some(take));
                    } else {
                        drop(published);
                        app.discover_recordings(&ctx);
                    }
                } else {
                    app.import_managed_recording(published);
                }
            } else if session.approved_take.is_none() {
                app.import_recording_with_webcam(
                    recording.path,
                    recording.cursor_path,
                    recording.webcam,
                );
            }
        }
        Completion::Stopped(Err(error)) if pending.managed => {
            app.notify(
                ct_i18n::tr!("recording-managed-failed", error = error.to_string()),
                true,
            );
            app.discover_recordings(&ctx);
        }
        Completion::Stopped(Err(error)) if session.approved_take.is_none() => {
            super::report_failure(app, error, pending.files)
        }
        Completion::Stopped(Err(error)) => {
            app.notify(
                ct_i18n::tr!("recording-managed-failed", error = error.to_string()),
                true,
            );
        }
        Completion::Discarded(Ok(())) => {}
        Completion::Discarded(Err(error)) => {
            app.notify(
                ct_i18n::tr!("recording-discard-failed", error = error.to_string()),
                true,
            );
            app.discover_recordings(&ctx);
        }
        Completion::WorkerFailed => {
            app.notify(tr("recorder-finalizer-worker-failed"), true);
            app.discover_recordings(&ctx);
        }
    }
    if let Some(error) = session.markers.error {
        app.notify(ct_i18n::tr!("recorder-marker-failed", error = error), true);
    }
}

#[cfg(test)]
#[path = "async_stop_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "restore_tests.rs"]
mod restore_tests;
