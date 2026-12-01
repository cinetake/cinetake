//! Window startup checks before setup ownership changes and after countdown.
use super::*;
use ct_capture::win::window_target::WindowTargetError;

#[path = "window_start/input_hook_error.rs"]
mod input_hook_error;

/// One owned start attempt, reusable by the recorder's startup worker.
pub(crate) type Starter = Box<
    dyn FnOnce(
            RecordingSettings,
            Option<Webcam>,
            Option<ct_capture::recovery::Registry>,
        ) -> Result<Box<Recorder>, RecorderError>
        + Send
        + 'static,
>;

pub(super) fn managed_starter() -> Starter {
    Box::new(|settings, mut camera, registry| {
        after_countdown(
            &settings,
            &mut camera,
            registry.as_ref(),
            ct_capture::win::window_target::check,
            Recorder::start_managed,
        )
        .map(Box::new)
    })
}

pub(super) fn check_source(
    source: &CaptureSource,
    inspect: impl FnOnce(usize) -> Result<(), WindowTargetError>,
) -> Result<(), WindowTargetError> {
    if let CaptureSource::Window(handle) = source {
        inspect(*handle)?;
    }
    Ok(())
}

pub(super) fn after_countdown<T>(
    settings: &RecordingSettings,
    camera: &mut Option<Webcam>,
    registry: Option<&ct_capture::recovery::Registry>,
    inspect: impl FnOnce(usize) -> Result<(), WindowTargetError>,
    start: impl FnOnce(
        RecordingSettings,
        Option<Webcam>,
        ct_capture::recovery::Session,
    ) -> Result<T, RecorderError>,
) -> Result<T, RecorderError> {
    check_source(&settings.source, inspect)?;
    registry
        .ok_or_else(|| std::io::Error::other("recording recovery directory is unavailable"))
        .and_then(|registry| registry.begin(&settings.output))
        .map_err(RecorderError::from)
        .and_then(|recovery| start(settings.clone(), camera.take(), recovery))
}

#[cfg(test)]
#[path = "window_start_tests.rs"]
mod tests;

pub(super) fn message(error: WindowTargetError) -> String {
    tr(match error {
        WindowTargetError::Missing => "recorder-window-missing",
        WindowTargetError::Minimized => "recorder-window-minimized",
    })
}

pub(super) fn error_text(error: &RecorderError) -> String {
    match error {
        RecorderError::WindowTarget(error) => message(*error),
        RecorderError::InputHook(error) => input_hook_error::text(*error, &ct_i18n::translator()),
        RecorderError::Interrupted { error, .. } => error_text(error),
        error => error.to_string(),
    }
}
