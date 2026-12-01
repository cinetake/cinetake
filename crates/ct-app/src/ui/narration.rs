//! Voice narration drawer: records the microphone while the timeline plays from the
//! playhead, then places the recording on a free track where it began.

use crate::ui::widgets::ComboBoxExt as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ct_capture::audio::{AudioCapture, default_input_device, input_devices, monitor_microphone};
use ct_capture::{VoiceError, VoiceRecorder};
use ct_i18n::tr;
use ct_model::{MediaItem, Time};
use egui::{Button, Color32, ComboBox, Context, RichText, Sense, Ui, vec2};
use egui_phosphor::regular as icon;

use crate::app::EditorApp;
use crate::theme::{Palette, brand};
use crate::ui::tools::Tool;

pub mod commands;
mod ownership;

#[cfg(test)]
mod begin_tests;
#[cfg(test)]
mod catalog_tests;
#[cfg(test)]
mod ownership_tests;
#[cfg(test)]
mod partial_tests;
#[cfg(test)]
mod pending_ready_tests;

/// Height of the level meter.
const METER_HEIGHT: f32 = 8.0;
/// How fast the meter falls back after a peak (per frame).
const METER_DECAY: f32 = 0.85;
/// Repaint interval while the meter or the recording time moves.
const METER_REPAINT: Duration = Duration::from_millis(33);

/// The microphone opened only for the level meter, while the drawer shows.
struct Monitor {
    microphone: Option<String>,
    /// `None` when the microphone could not be opened (not retried every frame).
    capture: Option<AudioCapture>,
}

/// A narration being recorded.
struct Session {
    recorder: VoiceRecorder,
    /// Original document, local timeline and position, retained through probing.
    owner: ownership::Owner,
    /// Whether the timeline plays along (it does not when the playhead is at its end).
    playing: bool,
}

/// Drawer settings and the running narration.
pub struct NarrationState {
    /// Microphones, listed when the drawer is first shown and on refresh.
    microphones: Option<Vec<String>>,
    /// Name of the system's default microphone, listed with the others.
    default_microphone: Option<String>,
    /// `None`: the system's default microphone.
    microphone: Option<String>,
    /// Silence the timeline while recording, so the microphone does not pick it up.
    pub mute_timeline: bool,
    monitor: Option<Monitor>,
    /// Smoothed level shown by the meter, 0..=1.
    level: f32,
    session: Option<Session>,
    /// Narrations being probed, with the timeline position they belong at.
    pending: Vec<PendingNarration>,
}

struct PendingNarration {
    path: PathBuf,
    owner: ownership::Owner,
}

impl Default for NarrationState {
    fn default() -> Self {
        Self {
            microphones: None,
            default_microphone: None,
            microphone: None,
            mute_timeline: true,
            monitor: None,
            level: 0.0,
            session: None,
            pending: Vec::new(),
        }
    }
}

impl NarrationState {
    /// Uses an already enumerated device catalog without opening a microphone.
    pub fn from_devices(microphones: Vec<String>, default_microphone: Option<String>) -> Self {
        Self {
            microphones: Some(microphones),
            default_microphone,
            ..Self::default()
        }
    }
    /// Whether a narration take is being recorded right now.
    pub fn is_recording(&self) -> bool {
        self.session.is_some()
    }

    /// Whether a microphone was found (after the drawer was shown once).
    pub fn has_microphones(&self) -> bool {
        self.microphones.as_ref().is_some_and(|m| !m.is_empty())
    }

    fn refresh(&mut self) {
        let list = input_devices();
        self.apply_catalog(list, default_input_device());
    }

    /// Applies an enumerated catalog without opening any audio device.
    fn apply_catalog(&mut self, list: Vec<String>, default_microphone: Option<String>) {
        // Only the user may replace an explicit choice with Default or another
        // device. A vanished selection remains unavailable until that choice.
        self.microphones = Some(list);
        self.default_microphone = default_microphone;
        self.monitor = None;
        self.level = 0.0;
    }

    /// Selects the microphone explicitly, without opening or enumerating devices.
    /// A running take keeps its original source until it is finished.
    pub fn select_microphone(&mut self, microphone: Option<String>) {
        if self.session.is_none() && self.microphone != microphone {
            self.microphone = microphone;
            self.monitor = None;
            self.level = 0.0;
        }
    }

    fn microphone_available(&self) -> bool {
        self.microphone
            .as_ref()
            .or(self.default_microphone.as_ref())
            .is_some_and(|name| {
                self.microphones
                    .as_ref()
                    .is_some_and(|devices| devices.contains(name))
            })
    }

    fn missing_microphone(&self) -> Option<&str> {
        self.microphone.as_deref().filter(|name| {
            self.microphones
                .as_ref()
                .is_some_and(|devices| !devices.iter().any(|device| device == name))
        })
    }
}

/// Claim the name before opening the device, including across editor processes.
fn reserve_narration_path(dir: &Path, stamp: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    for n in 1u64.. {
        let path = if n == 1 {
            dir.join(format!("Narration {stamp}.mka"))
        } else {
            dir.join(format!("Narration {stamp} ({n}).mka"))
        };
        match std::fs::File::create_new(&path) {
            Ok(_) => return Ok(path),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    unreachable!()
}

pub fn show(ui: &mut Ui, app: &mut EditorApp, palette: &Palette) {
    if app.state.narration.microphones.is_none() {
        app.state.narration.refresh();
    }
    let can_start = commands::Command::Start.enabled(app);
    let can_stop = commands::Command::Stop.enabled(app);
    let can_refresh = commands::Command::Refresh.enabled(app);
    let can_mute = commands::Command::ToggleMute.enabled(app);
    let disabled_hint = (if app.state.narration.session.is_some() {
        commands::Command::Stop
    } else {
        commands::Command::Start
    })
    .disabled_hint(app);
    let mut command = None;
    let state = &mut app.state.narration;
    ui.label(
        RichText::new(tr("narration-hint"))
            .small()
            .color(palette.text_weak),
    );
    ui.add_space(8.0);

    let recording = state.session.is_some();
    let has_microphone = state.has_microphones();
    if let Some(device) = state.missing_microphone() {
        ui.colored_label(
            Color32::YELLOW,
            ct_i18n::tr!("prefs-device-unavailable", device = device.to_owned()),
        );
    }
    if has_microphone {
        if microphone_picker(ui, state, palette, recording, can_refresh) {
            command = Some(commands::Command::Refresh);
        }
    } else {
        crate::ui::tools::empty_state(ui, icon::MICROPHONE_SLASH, &tr("narration-no-mic"), palette);
        ui.add_space(4.0);
        if ui
            .add_enabled(
                can_refresh,
                egui::Button::new(format!(
                    "{}  {}",
                    icon::ARROWS_CLOCKWISE,
                    tr("narration-refresh")
                )),
            )
            .clicked()
        {
            command = Some(commands::Command::Refresh);
        }
    }
    ui.add_space(8.0);

    // The level: of the recording, or of the meter's own stream before it.
    let peak = match &state.session {
        Some(session) => Some(session.recorder.level()),
        None if state.microphone_available() => Some(monitor_level(state)),
        None => None,
    };
    if let Some(peak) = peak {
        state.level = peak.max(state.level * METER_DECAY);
        ui.label(RichText::new(tr("narration-level")).color(palette.text_weak));
        level_meter(ui, state.level, palette);
        ui.add_space(8.0);
    }
    let mut mute = state.mute_timeline;
    if ui
        .add_enabled(
            can_mute,
            egui::Checkbox::new(&mut mute, tr("narration-mute")),
        )
        .changed()
    {
        command = Some(commands::Command::ToggleMute);
    }
    ui.add_space(10.0);

    let width = ui.available_width();
    let (glyph, label) = if recording {
        (icon::STOP, "narration-stop")
    } else {
        (icon::RECORD, "narration-start")
    };
    let button = Button::new(
        RichText::new(format!("{glyph}  {}", tr(label)))
            .color(Color32::WHITE)
            .strong(),
    )
    .fill(brand::RECORD)
    .min_size(vec2(width, 32.0));
    let clicked = ui
        .add_enabled(if recording { can_stop } else { can_start }, button)
        .on_disabled_hover_text(disabled_hint)
        .clicked();
    if let Some(session) = &state.session {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let blink = (ui.input(|i| i.time) * 2.0) as i64 % 2 == 0;
            let dot = if blink {
                brand::RECORD
            } else {
                brand::RECORD.gamma_multiply(0.35)
            };
            ui.label(RichText::new(icon::RECORD).color(dot));
            let elapsed = format_elapsed(session.recorder.elapsed());
            ui.label(
                RichText::new(ct_i18n::tr!("narration-recording", time = elapsed)).monospace(),
            );
        });
    }
    if clicked {
        command = Some(if recording {
            commands::Command::Stop
        } else {
            commands::Command::Start
        });
    }
    if let Some(command) = command {
        command.execute(app);
    }
}

fn microphone_picker(
    ui: &mut Ui,
    state: &mut NarrationState,
    palette: &Palette,
    recording: bool,
    can_refresh: bool,
) -> bool {
    ui.label(RichText::new(tr("narration-microphone")).color(palette.text_weak));
    let default_name = state.default_microphone.clone();
    let label = |name: &Option<String>| match name {
        Some(name) => name.clone(),
        None => match &default_name {
            Some(device) => format!("{} ({device})", tr("recorder-default-device")),
            None => tr("recorder-default-device"),
        },
    };
    ui.horizontal(|ui| {
        let mut chosen = state.microphone.clone();
        let refresh_width = 30.0;
        ui.add_enabled_ui(!recording, |ui| {
            ComboBox::from_id_salt("narration_mic")
                .width(ui.available_width() - refresh_width - ui.spacing().item_spacing.x)
                .truncate()
                .selected_text(label(&chosen))
                .show_choices(ui, |ui| {
                    ui.selectable_value(&mut chosen, None, label(&None));
                    for name in state.microphones.iter().flatten() {
                        ui.selectable_value(&mut chosen, Some(name.clone()), name.as_str());
                    }
                });
        });
        let refresh = crate::ui::widgets::icon_button(
            ui,
            icon::ARROWS_CLOCKWISE,
            &tr("narration-refresh"),
            can_refresh,
        )
        .clicked();
        state.select_microphone(chosen);
        refresh
    })
    .inner
}

/// Peak of the selected microphone since the last frame; opens it for the meter first.
fn monitor_level(state: &mut NarrationState) -> f32 {
    if state
        .monitor
        .as_ref()
        .is_none_or(|m| m.microphone != state.microphone)
    {
        let capture = monitor_microphone(state.microphone.as_deref())
            .map_err(|err| log::warn!("no level meter for the microphone: {err}"))
            .ok();
        state.monitor = Some(Monitor {
            microphone: state.microphone.clone(),
            capture,
        });
    }
    state
        .monitor
        .as_ref()
        .and_then(|m| m.capture.as_ref())
        .map_or(0.0, AudioCapture::take_peak)
}

fn level_meter(ui: &mut Ui, level: f32, palette: &Palette) {
    let (rect, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), METER_HEIGHT), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 3, palette.tab_hover);
    // Perceptual scale: dB from -60 to 0.
    let db = 20.0 * level.max(1e-6).log10();
    let fill = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
    let color = if fill > 0.92 {
        brand::RECORD
    } else if fill > 0.75 {
        brand::PLAYHEAD
    } else {
        Color32::from_rgb(0x2F, 0x9E, 0x6E)
    };
    painter.rect_filled(
        egui::Rect::from_min_size(rect.min, vec2(rect.width() * fill, rect.height())),
        3,
        color,
    );
}

fn format_elapsed(t: Time) -> String {
    let s = t.as_seconds() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Starts recording the microphone and plays the timeline from the playhead.
fn start(app: &mut EditorApp) {
    let state = &mut app.state.narration;
    // The meter's stream is closed before the recording opens the device.
    state.monitor = None;
    let dir = app.settings.recordings_dir();
    let recorder = reserve_narration_path(&dir, &crate::recording_paths::filename_stamp())
        .map_err(VoiceError::from)
        .and_then(|path| {
            let result = VoiceRecorder::open(state.microphone.as_deref(), path.clone());
            if result.is_err() {
                let _ = std::fs::remove_file(path);
            }
            result
        });
    match recorder {
        Ok(recorder) => begin(app, recorder),
        Err(err) => app.notify(
            ct_i18n::tr!("narration-failed", error = err.to_string()),
            true,
        ),
    }
}

/// Adopts an already-open source without enumerating or opening audio devices.
/// On rejection the caller retains the unchanged source and owns its shutdown.
/// Successful adoption starts the source at the current document, scope and
/// playhead, excluding device-open time from the take.
pub fn begin_from_recorder(
    app: &mut EditorApp,
    recorder: VoiceRecorder,
) -> Result<(), Box<VoiceRecorder>> {
    if !commands::can_begin(app) {
        return Err(Box::new(recorder));
    }
    begin(app, recorder);
    Ok(())
}

fn begin(app: &mut EditorApp, recorder: VoiceRecorder) {
    app.finish_live_edit();
    let start = app.state.playhead;
    let playing = start < app.timeline_end();
    app.player.seek(start);
    if app.state.narration.mute_timeline {
        app.player.set_muted(true);
    }
    if playing {
        app.player.play();
    }
    recorder.begin();
    app.state.narration.session = Some(Session {
        recorder,
        owner: ownership::Owner::capture(app, start),
        playing,
    });
}

/// Whether a narration is being recorded, or was recorded and is not placed on the
/// timeline yet. A completed probe still waits while a live gesture owns the
/// project; leaving the document before adoption would discard that pending take.
pub fn in_progress(app: &EditorApp) -> bool {
    let state = &app.state.narration;
    state.session.is_some()
        || state.pending.iter().any(|pending| {
            app.media.entries().iter().any(|entry| {
                entry.path == pending.path
                    && matches!(
                        entry.status,
                        crate::media_library::EntryStatus::Analyzing
                            | crate::media_library::EntryStatus::Ready
                    )
            })
        })
}

/// Ends a running narration: stops playback and imports the recording, which is placed
/// once probed.
pub fn finish(app: &mut EditorApp) {
    let Some(session) = app.state.narration.session.take() else {
        return;
    };
    if session.playing {
        app.player.pause();
    }
    app.player.set_muted(false);
    match session.recorder.stop() {
        Ok(recording) => import_owned(app, recording.path, session.owner),
        Err(VoiceError::Interrupted { recording, error }) => {
            app.notify(
                ct_i18n::tr!(
                    "recorder-failed-partial",
                    error = error.to_string(),
                    path = recording.path.display().to_string()
                ),
                true,
            );
            import_owned(app, recording.path, session.owner);
        }
        Err(VoiceError::NoAudio) => app.notify(tr("narration-empty"), false),
        Err(err) => app.notify(
            ct_i18n::tr!("narration-failed", error = err.to_string()),
            true,
        ),
    }
}

/// Imports a narration file; once probed it is placed at `start` on a free track.
pub fn import(app: &mut EditorApp, path: PathBuf, start: Time) {
    let owner = ownership::Owner::capture(app, start);
    import_owned(app, path, owner);
}

fn import_owned(app: &mut EditorApp, path: PathBuf, owner: ownership::Owner) {
    app.media.observe_project(app.doc.root_project());
    if app.media.import([path.clone()]).is_empty() {
        // Already in the media bin (cannot happen for a new recording's unique name).
        log::warn!("narration {} was imported before", path.display());
        return;
    }
    app.state
        .narration
        .pending
        .push(PendingNarration { path, owner });
}

/// Adds a probed narration to the project and places it, as one undo step. Other media
/// is handed back.
pub fn adopt(app: &mut EditorApp, item: MediaItem) -> Option<MediaItem> {
    let state = &mut app.state.narration;
    let Some(index) = state
        .pending
        .iter()
        .position(|pending| pending.path == item.path)
    else {
        return Some(item);
    };
    let pending = state.pending.swap_remove(index);
    pending.owner.place(app, item)
}

/// Per-frame upkeep: ends the narration when playback is paused before the end of the
/// timeline or the recording fails, keeps the timeline audible otherwise, and closes
/// the meter's microphone when the drawer is hidden.
pub fn update(app: &mut EditorApp, ctx: &Context) {
    let visible = app.settings.show_tools && app.state.active_tool == Tool::Narration;
    let end = app.timeline_end();
    let state = &mut app.state.narration;
    if !visible {
        state.monitor = None;
    }
    let metering = state.monitor.as_ref().is_some_and(|m| m.capture.is_some());
    if state.session.is_some() || metering {
        // The meter and the recording time move.
        ctx.request_repaint_after(METER_REPAINT);
    }
    let Some(session) = &state.session else {
        // A narration dropped with the project it belonged to leaves no muted timeline.
        if app.player.is_muted() {
            app.player.set_muted(false);
        }
        return;
    };
    let paused = session.playing && !app.player.is_playing() && app.player.position() < end;
    if paused || session.recorder.has_failed() {
        finish(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narration_names_never_reuse_existing_files() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        let first = reserve_narration_path(dir, "stamp").unwrap();
        std::fs::write(&first, b"previous recording").unwrap();
        let paths = std::thread::scope(|scope| {
            let attempts: Vec<_> = (0..4)
                .map(|_| scope.spawn(|| reserve_narration_path(dir, "stamp").unwrap()))
                .collect();
            attempts
                .into_iter()
                .map(|worker| worker.join().unwrap())
                .collect::<std::collections::HashSet<_>>()
        });
        assert_eq!(paths.len(), 4);
        for n in 2..=5 {
            assert!(paths.contains(&dir.join(format!("Narration stamp ({n}).mka"))));
        }
        for path in paths {
            std::fs::remove_file(path).unwrap();
        }
        assert_eq!(std::fs::read(first).unwrap(), b"previous recording");
    }

    #[test]
    fn empty_simultaneous_take_cannot_remove_the_finalized_narration() {
        let directory = tempfile::tempdir().unwrap();
        let open = || {
            let path = reserve_narration_path(directory.path(), "same-second").unwrap();
            let (send, receive) = crossbeam_channel::unbounded();
            let recorder = VoiceRecorder::from_blocks(
                receive,
                48_000,
                ct_capture::RecordingClock::start(),
                path.clone(),
            )
            .unwrap();
            (recorder, send, path)
        };
        let (first, audio, path) = open();
        let (second, silent, empty_path) = open();
        let now = std::time::Instant::now();
        for block in 1..=20 {
            audio
                .send(ct_capture::audio::AudioBlock {
                    samples: vec![0.25; 960],
                    received: now + Duration::from_millis(block * 10),
                })
                .unwrap();
        }
        drop(audio);
        assert_eq!(first.stop().unwrap().path, path);
        let bytes = std::fs::read(&path).unwrap();
        drop(silent);
        assert!(matches!(second.stop(), Err(VoiceError::NoAudio)));
        assert!(!empty_path.exists());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        assert!(ct_media::probe(&path).unwrap().duration > Time::ZERO);
    }

    #[test]
    fn elapsed_time_reads_minutes_and_seconds() {
        assert_eq!(format_elapsed(Time::from_seconds(75.4)), "1:15");
        assert_eq!(format_elapsed(Time::ZERO), "0:00");
    }

    /// A recorder as `VoiceRecorder::open` leaves it (its clock waits for `begin`),
    /// fed by `blocks` instead of a microphone.
    fn waiting_recorder(
        name: &str,
    ) -> (
        VoiceRecorder,
        crossbeam_channel::Sender<ct_capture::audio::AudioBlock>,
        PathBuf,
    ) {
        let path = std::env::temp_dir()
            .join(format!("ct-narration-{}", std::process::id()))
            .join(name);
        let clock = ct_capture::RecordingClock::start();
        clock.pause();
        let (tx, rx) = crossbeam_channel::unbounded();
        let recorder = VoiceRecorder::from_blocks(rx, 48_000, clock, path.clone()).unwrap();
        (recorder, tx, path)
    }

    fn app() -> EditorApp {
        let settings = crate::settings::Settings {
            language: Some(ct_i18n::Language::English),
            ..Default::default()
        };
        EditorApp::new(&Context::default(), settings, None, None)
    }

    #[test]
    fn the_narration_starts_with_the_timeline_not_with_the_microphone() {
        let mut app = app();
        let (recorder, _blocks, path) = waiting_recorder("lead.mka");
        // Opening a slow microphone.
        std::thread::sleep(Duration::from_millis(200));
        // The moment the clock ran before it was paused.
        let opened = recorder.elapsed();
        let beginning = std::time::Instant::now();
        begin(&mut app, recorder);
        let elapsed = || {
            let session = app.state.narration.session.as_ref().unwrap();
            session.recorder.elapsed()
        };
        let at_start = elapsed();
        // No more than the time since `begin` (however long a busy machine took).
        let since_begin = opened + Time::from_seconds(beginning.elapsed().as_secs_f64());
        assert!(
            at_start <= since_begin,
            "the file runs {at_start:?} ahead of the timeline ({since_begin:?})"
        );
        // And it runs from here on.
        std::thread::sleep(Duration::from_millis(60));
        assert!(elapsed() >= Time::from_millis(50), "{:?}", elapsed());
        assert!(in_progress(&app));
        app.state
            .narration
            .session
            .take()
            .unwrap()
            .recorder
            .discard();
        assert!(!in_progress(&app));
        assert!(!path.exists());
    }

    #[test]
    fn a_new_project_waits_for_the_narration_and_asks_to_save_it() {
        let mut app = app();
        assert!(!app.doc.is_dirty());
        let (recorder, blocks, path) = waiting_recorder("kept.mka");
        begin(&mut app, recorder);
        // Each stereo block contains 10 ms of samples captured after begin.
        // Its sample-clock end is independent of how fast this loop sends it.
        let start = std::time::Instant::now();
        for index in 0..20 {
            blocks
                .send(ct_capture::audio::AudioBlock {
                    samples: vec![0.25; 960],
                    received: start + Duration::from_millis(10 * (index + 1)),
                })
                .unwrap();
        }
        app.request(crate::app::Pending::NewProject);
        // The narration is finished and goes into this project; the user is asked
        // before the project is left.
        assert!(app.state.narration.session.is_none());
        assert_eq!(app.state.pending, Some(crate::app::Pending::NewProject));
        assert!(in_progress(&app), "it is being placed");
        assert!(path.exists());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_take_that_recorded_nothing_does_not_ask_to_save() {
        let mut app = app();
        // A microphone that sends nothing (muted by its switch, say).
        let (recorder, _blocks, path) = waiting_recorder("empty.mka");
        begin(&mut app, recorder);
        app.request(crate::app::Pending::NewProject);
        // Nothing changed in the project, so the new one opens right away.
        assert!(app.state.narration.session.is_none());
        assert_eq!(app.state.pending, None);
        assert!(!in_progress(&app));
        assert!(!app.doc.is_dirty());
        assert!(!path.exists(), "an empty take leaves no file");
    }
}
