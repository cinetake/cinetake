//! Startup remains owned by the bar until adoption or background cleanup completes.

use super::*;

mod job;
use job::{Completion, Input, Job, Poll};

pub(super) struct Pending {
    job: Job,
}

impl Pending {
    pub fn new(
        settings: RecordingSettings,
        camera: Option<Webcam>,
        registry: Option<ct_capture::recovery::Registry>,
        starter: window_start::Starter,
    ) -> Self {
        Self {
            job: Job::new(
                Input {
                    settings,
                    camera,
                    registry,
                },
                starter,
            ),
        }
    }
    pub fn start(&mut self, ctx: &Context) {
        self.job.start(ctx);
    }

    pub fn cancel(&mut self, ctx: &Context) {
        self.job.cancel();
        // A failed launch still owns its inputs. Retry only their cancellation
        // cleanup; Work::run checks cancellation before opening any source.
        self.job.start(ctx);
    }

    pub fn stop_preserving(&mut self, ctx: &Context) {
        self.job.preserve();
        self.job.start(ctx);
    }

    pub fn keep_folder(&mut self, folder: std::sync::Arc<crate::automation::recording::Folder>) {
        self.job.keep_folder(folder);
    }

    /// Reuse startup custody only to release a countdown preview off the UI thread.
    pub fn cancelled_countdown(
        settings: RecordingSettings,
        camera: Webcam,
        starter: Option<window_start::Starter>,
    ) -> Self {
        // No source opening or recovery registration is allowed after Cancel.
        // Missing startup work still has an inert fallback, never a native opener.
        let starter = starter.unwrap_or_else(|| Box::new(|_, _, _| Err(RecorderError::NoFrames)));
        let mut pending = Self::new(settings, Some(camera), None, starter);
        pending.job.cancel();
        pending
    }
}

pub(super) fn hotkeys(ctx: &Context, session: &mut RecordingSession) -> bool {
    let Phase::Starting(pending) = &mut session.phase else {
        return false;
    };
    let mut stopped = false;
    // Process Stop before taking Ready. Pause and Marker cannot leak into a
    // newly adopted recorder; only Stop cancels a startup attempt.
    while let Ok(event) = GlobalHotKeyEvent::receiver().try_recv() {
        if event.state == HotKeyState::Pressed
            && session
                .restore
                .stop_key()
                .is_some_and(|key| key.id() == event.id)
        {
            stopped = true;
            if let Some(take) = &session.approved_take {
                take.set(RecordingState::Retiring);
                pending.stop_preserving(ctx);
            } else {
                pending.job.cancel();
            }
        }
    }
    stopped
}

pub(super) fn show(ui: &mut Ui, app: &mut EditorApp) {
    let ctx = ui.ctx().clone();
    let Some(session) = app.recording.as_mut() else {
        return;
    };
    hotkeys(&ctx, session);
    let Phase::Starting(pending) = &mut session.phase else {
        return;
    };
    let content = egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(BAR_FILL).inner_margin(8))
        .show(ui, |ui| {
            if let Some(owner) = &session.approved_take {
                ui.label(super::take_label(owner));
            }
            starting_status_panel(
                ui,
                pending.job.cancelling,
                pending.job.spawn_error.as_deref(),
            )
        });
    match content.inner.inner {
        Some(Command::Cancel) => {
            if let Some(take) = &session.approved_take {
                take.set(RecordingState::Retiring);
                pending.stop_preserving(&ctx);
            } else {
                pending.job.cancel();
            }
        }
        Some(Command::Retry) => pending.job.start(&ctx),
        None => {}
    }
    let height = (content.inner.response.rect.height() + 16.0)
        .ceil()
        .max(BAR_SIZE[1]);
    if height != session.bar_height {
        session.bar_height = height;
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(session.bar_width, height)));
    }
    ctx.request_repaint_after(Duration::from_millis(100));
    poll(&ctx, app);
}

pub(super) fn poll(ctx: &Context, app: &mut EditorApp) {
    let Some(session) = app.recording.as_mut() else {
        return;
    };
    let Phase::Starting(pending) = &mut session.phase else {
        return;
    };
    let Some(result) = pending.job.poll() else {
        return;
    };
    match result {
        Poll::Ready(recorder) => {
            session.phase = Phase::Recording(recorder);
            session.recording_since = Some(Instant::now());
            if let Some(take) = &session.approved_take {
                take.set(RecordingState::Recording);
            }
            ctx.request_repaint();
        }
        Poll::Finished(completion) => {
            let session = app
                .recording
                .take()
                .expect("startup owns the recording session");
            let hwnd = session.restore.hwnd;
            if ctx.input(|input| input.viewport().visible() == Some(false)) {
                super::restore_after_hidden_stop(ctx);
            }
            restore_window(ctx, session.restore);
            show_in_capture(hwnd);
            if let Some(take) = &session.approved_take {
                take.set(match &completion {
                    Completion::Cancelled(Ok(())) => RecordingState::Cancelled,
                    Completion::Preserved => RecordingState::Recoverable,
                    _ => RecordingState::Failed,
                });
            }
            match completion {
                Completion::Cancelled(Ok(())) => {}
                Completion::Preserved => app.discover_recordings(ctx),
                Completion::Cancelled(Err(error)) => {
                    app.notify(
                        ct_i18n::tr!("recording-discard-failed", error = error.to_string()),
                        true,
                    );
                    app.discover_recordings(ctx);
                }
                Completion::Failed(error) => {
                    app.notify(
                        ct_i18n::tr!("recorder-failed", error = window_start::error_text(&error)),
                        true,
                    );
                    app.discover_recordings(ctx);
                }
                Completion::WorkerFailed | Completion::Adopted => {
                    app.notify(tr("recorder-start-worker-failed"), true);
                    app.discover_recordings(ctx);
                }
            }
        }
    }
}
