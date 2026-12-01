//! Explicit editing-only proxy controls for the selected original media item.
use super::{EditorApp, MediaId, TileAction, commands::Command, tr};
use crate::proxies::Status;

const COMMANDS: [Command; 7] = [
    Command::GenerateProxy,
    Command::GenerateProxy360,
    Command::GenerateProxy1080,
    Command::UseProxy,
    Command::UseOriginal,
    Command::CancelProxy,
    Command::RemoveProxy,
];

pub(super) fn show(ui: &mut egui::Ui, app: &mut EditorApp) {
    let Some(id) = app.state.selected_media else {
        return;
    };
    if !app
        .root_project()
        .media(id)
        .is_some_and(|item| item.info.kind() == Some(ct_model::MediaKind::Video))
    {
        return;
    }
    ui.group(|ui| {
        ui.strong(tr("proxy-title"));
        let status = app.proxies.status(id);
        let message = match &status {
            Status::Running { frames: 0, .. } => tr("proxy-working"),
            Status::Running { frames, .. } => ct_i18n::tr!("proxy-frames", frames = *frames as i64),
            Status::Cancelling => tr("proxy-cancelling"),
            Status::Removing => tr("proxy-remove"),
            Status::Ready { .. } | Status::Cancelled if app.proxies.enabled(id) => {
                tr("proxy-active")
            }
            Status::Cancelled if app.proxies.ready_streams(id) > 0 => tr("proxy-ready"),
            Status::Ready { .. } => tr("proxy-ready"),
            Status::Failed(error) => failure_message(error),
            Status::Idle | Status::Cancelled => tr("proxy-none"),
        };
        ui.horizontal_wrapped(|ui| {
            if matches!(
                status,
                Status::Running { .. } | Status::Cancelling | Status::Removing
            ) {
                ui.spinner();
            }
            ui.label(message);
        });
        if let Status::Ready { unsupported, .. } = &status
            && *unsupported > 0
        {
            ui.label(ct_i18n::tr!("proxy-partial", count = *unsupported as i64));
        }
        if let Some(profile) = app.proxies.profile(id) {
            ui.label(ct_i18n::tr!(
                "proxy-profile-current",
                height = profile.max_size()[1] as i64
            ));
        }
        ui.label(tr("proxy-hint"));
        if app.media.proxy_cache().proxy_epoch().is_none() {
            ui.label(tr("proxy-cache-required"));
        }
        ui.horizontal_wrapped(|ui| {
            for command in COMMANDS {
                // Keep Generate visible even when unavailable, making the cache
                // prerequisite discoverable. Only applicable runtime actions show.
                if command != Command::GenerateProxy && !command.enabled_for(app, id) {
                    continue;
                }
                if ui
                    .add_enabled(
                        command.enabled_for(app, id),
                        egui::Button::new(command.label()),
                    )
                    .clicked()
                {
                    command.execute_for(app, ui.ctx(), id);
                }
            }
        });
    });
    ui.add_space(6.0);
}

pub(super) fn failure_message(error: &crate::proxies::Failure) -> String {
    use crate::proxies::Failure;
    match error {
        Failure::Disabled => tr("proxy-cache-required"),
        Failure::Busy => tr("proxy-error-busy"),
        Failure::Budget => tr("proxy-error-budget"),
        Failure::Stale => tr("proxy-error-stale"),
        Failure::Cancelled => tr("proxy-error-cancelled"),
        Failure::WorkerFailed => tr("proxy-error-worker"),
        Failure::Storage(detail) | Failure::Generation(detail) => {
            ct_i18n::tr!("proxy-error", error = detail.as_str())
        }
    }
}

pub(super) fn menu(
    ui: &mut egui::Ui,
    app: &EditorApp,
    id: MediaId,
    action: &mut Option<TileAction>,
) {
    if !app
        .root_project()
        .media(id)
        .is_some_and(|item| item.info.kind() == Some(ct_model::MediaKind::Video))
    {
        return;
    }
    for command in COMMANDS {
        if ui
            .add_enabled(
                command.enabled_for(app, id),
                egui::Button::new(command.label()),
            )
            .clicked()
        {
            *action = Some(TileAction::Command(command, id));
            ui.close();
        }
    }
}
