//! Narrow bridge from local approval to the ordinary recording bar.
use super::*;

pub(crate) fn begin_approved(
    ctx: &Context,
    app: &mut EditorApp,
    settings: RecordingSettings,
    take: Take,
    starter: Option<ApprovedStarter>,
) -> bool {
    if app.recording.is_some()
        || app.is_placing_narration()
        || app.is_placing_recording()
        || !take.belongs_to(app)
    {
        return false;
    }
    let Some(folder) = take.folder() else {
        return false;
    };
    let starter = starter.unwrap_or_else(window_start::managed_starter);
    let starter = Box::new(move |settings, camera, registry| {
        folder.validate()?;
        starter(settings, camera, registry)
    });
    let Ok(Some(session)) = prepare_recording(
        ctx,
        app,
        settings,
        StartProfile {
            countdown: true,
            approved_take: Some(take.clone()),
            starter,
        },
        || None,
        ct_capture::win::window_target::check,
    ) else {
        return false;
    };
    if let Some(hwnd) = session.restore.hwnd {
        win::exclude_from_capture(hwnd, true);
    }
    enter_recording_bar(ctx, app, session);
    take.set(RecordingState::Countdown);
    ctx.request_repaint();
    true
}

fn owned(app: &EditorApp, take: &Take) -> bool {
    app.recording
        .as_ref()
        .and_then(|session| session.approved_take.as_ref())
        .is_some_and(|owner| owner.same(take))
}

pub(crate) fn pause_approved(
    app: &mut EditorApp,
    ctx: &Context,
    take: &Take,
    paused: bool,
) -> bool {
    if !owned(app, take) || !take.belongs_to(app) {
        return false;
    }
    let session = app.recording.as_mut().expect("matching take");
    let Phase::Recording(recorder) = &session.phase else {
        return false;
    };
    if recorder.is_paused() != paused {
        apply_bar_action(session, BarAction::TogglePause);
        ctx.request_repaint();
    }
    true
}

pub(crate) fn stop_approved(app: &mut EditorApp, ctx: &Context, take: &Take) {
    if !owned(app, take) {
        return;
    }
    let session = app.recording.as_mut().expect("matching take");
    match &mut session.phase {
        Phase::Starting(pending) => {
            take.set(RecordingState::Retiring);
            pending.stop_preserving(ctx);
        }
        Phase::Finishing(_) => {}
        Phase::Countdown { .. } | Phase::Recording(_) => finish_session(ctx, app, Outcome::Stop),
    }
    if ctx.input(|i| i.viewport().visible() == Some(false)) {
        // The same restoration as the native Close path keeps finalization,
        // recovery prompts and an existing spawn-retry control reachable.
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
    }
    ctx.request_repaint();
}

pub(super) fn close_approved(ctx: &Context, app: &mut EditorApp) -> bool {
    if !ctx.input(|input| input.viewport().close_requested()) {
        return false;
    }
    let Some(take) = app
        .recording
        .as_ref()
        .and_then(|session| session.approved_take.clone())
    else {
        return false;
    };
    ctx.send_viewport_cmd(ViewportCommand::CancelClose);
    stop_approved(app, ctx, &take);
    true
}

pub(crate) fn hidden_approved_close(ctx: &Context, app: &mut EditorApp) -> bool {
    ctx.input(|input| input.viewport().visible() == Some(false)) && close_approved(ctx, app)
}
