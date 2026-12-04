//! Cancellable preference drafts; path probes and persistence run off the UI thread.
use crate::settings::{
    PerformancePreferences, PreferencePaths, RecordingDefaults, Settings, ThemeChoice,
};
use crossbeam_channel::{Receiver, TryRecvError};
use ct_i18n::Language;
use std::{
    borrow::Cow,
    io::{self, Write},
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    pub language: Option<Language>,
    pub theme: ThemeChoice,
    pub paths: PreferencePaths,
    pub recording: RecordingDefaults,
    pub performance: PerformancePreferences,
    pub auto_check_updates: bool,
}
impl Draft {
    pub fn from_settings(settings: &Settings) -> Self {
        Self {
            language: settings.language,
            theme: settings.theme,
            paths: settings.paths.clone(),
            recording: settings.recording.clone(),
            performance: settings.performance.clone(),
            auto_check_updates: settings.auto_check_updates,
        }
    }
    /// Merge at Apply, retaining shortcuts, recent files and favorites changed since opening.
    pub fn merge(&self, current: &Settings) -> Settings {
        Settings {
            language: self.language,
            theme: self.theme,
            paths: self.paths.clone(),
            recording: self.recording.clone(),
            performance: self.performance.clone(),
            auto_check_updates: self.auto_check_updates,
            ..current.clone()
        }
    }
    pub fn valid(&self) -> bool {
        self.recording.valid() && self.performance.cache_limit_mib <= 8192
    }
}

/// What a finished Apply saved.
#[derive(Debug, Clone, PartialEq)]
pub struct Applied {
    /// The dialog's preferences applied to this instance's settings.
    pub requested: Settings,
    /// The settings saved: the requested ones plus what another running instance
    /// saved meanwhile (favorites, shortcuts, recent projects, ...).
    pub saved: Settings,
}

#[derive(Default)]
pub struct State {
    pub draft: Option<Draft>,
    pub error: Option<String>,
    pub tab: usize,
    pub devices: Option<Devices>,
    pending: Option<Receiver<Result<Applied, String>>>,
    settling: u8,
}
impl State {
    pub fn is_busy(&self) -> bool {
        self.pending.is_some()
    }
    pub fn is_settling(&self) -> bool {
        self.settling > 0
    }
    pub fn cancel(&mut self) {
        if !self.is_busy() {
            self.draft = None;
            self.error = None;
            self.devices = None;
        }
    }

    /// Validates and saves the draft over `current` in the background. `base` is
    /// what this instance last loaded or saved, so the save keeps what another
    /// running instance saved since (see [`validate_and_save_merged`]).
    pub fn apply(
        &mut self,
        current: &Settings,
        base: &Settings,
        settings_path: Option<PathBuf>,
        ctx: &egui::Context,
    ) {
        let Some(draft) = &self.draft else {
            return;
        };
        if !draft.valid() {
            self.error = Some(ct_i18n::tr("prefs-invalid"));
            return;
        }
        let candidate = draft.merge(current);
        let base = base.clone();
        self.error = None;
        let (sender, receiver) = crossbeam_channel::bounded(1);
        let ctx = ctx.clone();
        self.pending = Some(receiver);
        if let Err(error) = std::thread::Builder::new()
            .name("preferences-save".into())
            .spawn(move || {
                let result = validate_and_save_merged(&candidate, &base, settings_path.as_deref())
                    .map(|saved| Applied {
                        requested: candidate,
                        saved,
                    })
                    .map_err(|error| error.to_string());
                let _ = sender.send(result);
                ctx.request_repaint();
            })
        {
            self.pending = None;
            self.error = Some(error.to_string());
        }
    }

    pub fn poll(&mut self) -> Option<Result<Applied, String>> {
        self.settling = self.settling.saturating_sub(1);
        let result = match self.pending.as_ref()?.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(ct_i18n::tr("prefs-worker-error")),
        };
        self.pending = None;
        self.settling = 2;
        Some(result)
    }
}

#[derive(Default)]
pub struct Devices {
    /// Native display identity and its user-facing name.
    pub monitors: Vec<(String, String)>,
    pub microphones: Vec<String>,
    pub cameras: Vec<(String, String)>,
}
impl Devices {
    pub fn discover() -> Self {
        #[cfg(windows)]
        {
            Self {
                monitors: ct_capture::win::monitors()
                    .into_iter()
                    .map(|item| (item.device, item.name))
                    .collect(),
                microphones: ct_capture::audio::input_devices(),
                cameras: ct_capture::webcam::cameras()
                    .into_iter()
                    .map(|item| (item.id, item.name))
                    .collect(),
            }
        }
        #[cfg(not(windows))]
        {
            Self::default()
        }
    }
}

/// Resolve a saved native ID first. Older settings contain friendly names,
/// which are usable only while they identify exactly one display.
pub(crate) fn resolve_monitor<'a>(
    saved: &str,
    monitors: impl Iterator<Item = (&'a str, &'a str)>,
) -> Option<usize> {
    let mut legacy = None;
    let mut matches = 0;
    for (index, (id, name)) in monitors.enumerate() {
        if id == saved {
            return Some(index);
        }
        if name == saved {
            legacy = Some(index);
            matches += 1;
        }
    }
    if matches == 1 { legacy } else { None }
}

pub(crate) fn monitor_label<'a>(name: &'a str, device: &str, duplicate: bool) -> Cow<'a, str> {
    if duplicate {
        format!("{name} ({device})").into()
    } else {
        name.into()
    }
}

pub(crate) fn camera_display_name<'a>(id: &str, name: &'a str, index: usize) -> Cow<'a, str> {
    // Media Foundation supplies the symbolic link as the fallback name.
    if name.is_empty() || name == id {
        format!("{} {}", ct_i18n::tr("recorder-webcam"), index + 1).into()
    } else {
        name.into()
    }
}

pub fn cache_config(
    settings: &Settings,
    persistent: bool,
) -> Option<crate::media_cache::CacheConfig> {
    (settings.performance.cache_limit_mib > 0
        && (persistent || settings.paths.media_cache.is_some()))
    .then(|| crate::media_cache::CacheConfig {
        directory: settings.media_cache_dir(),
        max_bytes: u64::from(settings.performance.cache_limit_mib.min(8192)) * 1024 * 1024,
    })
}

fn probe_directory(path: &Path) -> io::Result<()> {
    if !path.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            ct_i18n::tr!("prefs-absolute-folder", path = path.display().to_string()),
        ));
    }
    std::fs::create_dir_all(path)?;
    let mut probe = tempfile::NamedTempFile::new_in(path)?;
    probe.write_all(b"preference folder probe")?;
    probe.flush()?;
    probe.close()
}

pub fn validate_and_save(settings: &Settings, settings_path: Option<&Path>) -> io::Result<()> {
    validate_folders(settings, settings_path.is_some())?;
    if let Some(path) = settings_path {
        settings.save_to(path)?;
    }
    Ok(())
}

/// [`validate_and_save`] over a file that another running instance may have
/// saved since this one loaded or saved `base` there: its changes to favorites,
/// shortcuts, recent projects and panels are kept (see [`Settings::merged_onto`]),
/// while the preferences are saved as the dialog showed and confirmed them.
/// Returns the settings saved.
pub fn validate_and_save_merged(
    settings: &Settings,
    base: &Settings,
    settings_path: Option<&Path>,
) -> io::Result<Settings> {
    validate_folders(settings, settings_path.is_some())?;
    let Some(path) = settings_path else {
        return Ok(settings.clone());
    };
    let merged = settings.merged_with_file(path, base);
    let mut saved = Draft::from_settings(settings).merge(&merged);
    // The update opt-in merges like a panel toggle: unchanged here, another
    // instance's newer choice on disk stays.
    saved.auto_check_updates = merged.auto_check_updates;
    saved.save_to(path)?;
    Ok(saved)
}

/// Probes the recordings and media cache folders that `settings` would use;
/// `persistent` settings also probe the default ones.
fn validate_folders(settings: &Settings, persistent: bool) -> io::Result<()> {
    // A diskless test/editor does not touch the user's default folders.
    if persistent || settings.paths.recordings.is_some() {
        probe_directory(&settings.recordings_dir())?;
    }
    if settings.paths.media_cache.is_some()
        || (persistent && settings.performance.cache_limit_mib > 0)
    {
        let directory = settings.media_cache_dir();
        probe_directory(&directory)?;
        let namespace = crate::media_cache::namespace_directory(&directory);
        if !namespace.try_exists()? {
            std::fs::create_dir(&namespace)?;
        }
        if !crate::media_cache::is_plain_directory(&namespace) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                ct_i18n::tr!(
                    "prefs-cache-namespace-invalid",
                    path = namespace.display().to_string()
                ),
            ));
        }
        probe_directory(&namespace)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn draft_merges_into_latest_settings_without_project_history() {
        let mut latest = Settings::default();
        let mut draft = Draft::from_settings(&latest);
        draft.performance.preview_quality = crate::settings::PreviewQuality::Quarter;
        latest.push_recent(PathBuf::from("opened-after-draft.ctproj"));
        latest.show_tools = false;
        let merged = draft.merge(&latest);
        assert_eq!(merged.recent_projects, latest.recent_projects);
        assert!(!merged.show_tools);
        assert_eq!(
            merged.performance.preview_quality,
            crate::settings::PreviewQuality::Quarter
        );
        assert_eq!(latest.performance, PerformancePreferences::default());
    }
    #[test]
    fn draft_applies_and_saves_the_automatic_proxy_opt_in() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.json");
        let mut current = Settings::default();
        current.paths.recordings = Some(directory.path().join("recordings"));
        current.paths.media_cache = Some(directory.path().join("cache"));
        current.save_to(&path).unwrap();
        let mut draft = Draft::from_settings(&current);
        assert!(!draft.performance.auto_preview_proxies, "off by default");
        draft.performance.auto_preview_proxies = true;
        assert!(draft.valid());
        assert!(!current.performance.auto_preview_proxies, "only a draft");
        let candidate = draft.merge(&current);
        assert!(candidate.performance.auto_preview_proxies);
        assert_eq!(Draft::from_settings(&candidate), draft);
        let saved = validate_and_save_merged(&candidate, &current, Some(&path)).unwrap();
        assert!(saved.performance.auto_preview_proxies);
        assert_eq!(Settings::load_from(&path), Some(saved));
    }
    #[test]
    fn update_check_opt_in_is_saved_reloaded_and_survives_another_instance() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.json");
        let mut original = Settings::default();
        original.paths.recordings = Some(directory.path().join("recordings"));
        original.paths.media_cache = Some(directory.path().join("cache"));
        original.save_to(&path).unwrap();
        assert!(!original.auto_check_updates, "off by default");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            !text.contains("auto_check_updates"),
            "default is not written"
        );

        // Instance A opts in through the dialog.
        let mut draft = Draft::from_settings(&original);
        draft.auto_check_updates = true;
        let candidate = draft.merge(&original);
        let saved = validate_and_save_merged(&candidate, &original, Some(&path)).unwrap();
        assert!(saved.auto_check_updates);
        let reloaded = Settings::load_from(&path).unwrap();
        assert!(reloaded.auto_check_updates);
        assert_eq!(reloaded, saved);

        // Instance B, loaded before A's change, applies an unrelated preference.
        let mut draft = Draft::from_settings(&original);
        draft.theme = crate::settings::ThemeChoice::Light;
        let candidate = draft.merge(&original);
        let saved = validate_and_save_merged(&candidate, &original, Some(&path)).unwrap();
        assert!(saved.auto_check_updates, "A's opt-in stays");
        assert_eq!(saved.theme, crate::settings::ThemeChoice::Light);

        // Opting out again removes the field from the file.
        let current = Settings::load_from(&path).unwrap();
        let mut draft = Draft::from_settings(&current);
        draft.auto_check_updates = false;
        let candidate = draft.merge(&current);
        validate_and_save_merged(&candidate, &current, Some(&path)).unwrap();
        assert!(!Settings::load_from(&path).unwrap().auto_check_updates);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("auto_check_updates"));
    }
    #[test]
    fn invalid_folder_preserves_saved_settings_and_leaves_no_probe_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let mut settings = Settings::default();
        settings.save_to(&path).unwrap();
        let before = std::fs::read(&path).unwrap();
        let file = dir.path().join("not-a-folder");
        std::fs::write(&file, b"keep").unwrap();
        settings.paths.recordings = Some(file);
        settings.paths.media_cache = Some(dir.path().join("cache"));
        assert!(validate_and_save(&settings, Some(&path)).is_err());
        assert_eq!(std::fs::read(path).unwrap(), before);
        let valid = dir.path().join("valid");
        probe_directory(&valid).unwrap();
        assert_eq!(std::fs::read_dir(valid).unwrap().count(), 0);
    }
}

#[cfg(test)]
#[path = "preferences/paths_tests.rs"]
mod paths_tests;
