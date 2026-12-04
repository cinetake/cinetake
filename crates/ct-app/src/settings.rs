//! Persistent user preferences (JSON in the platform config directory).

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use ct_i18n::Language;
use serde::{Deserialize, Serialize};

pub mod preferences;
pub use preferences::{
    CameraSize, PerformancePreferences, PreferencePaths, PreviewQuality, RecordingDefaults,
    RecordingSource,
};

/// Maximum number of entries in the recent-projects list.
pub const MAX_RECENT: usize = 10;

/// Name of the settings file in the config folder.
const SETTINGS_FILE: &str = "settings.json";

/// The product's platform folders (config, data).
pub(crate) fn app_dirs() -> Option<directories::ProjectDirs> {
    directories::ProjectDirs::from(
        ct_brand::APP_QUALIFIER,
        ct_brand::APP_ORGANIZATION,
        ct_brand::APP_NAME,
    )
}

/// Its platform folders under the names it had before, newest first.
pub(crate) fn previous_app_dirs() -> Vec<directories::ProjectDirs> {
    ct_brand::PREVIOUS_NAMES
        .iter()
        .filter_map(|(organization, name)| {
            directories::ProjectDirs::from(ct_brand::APP_QUALIFIER, organization, name)
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeChoice {
    #[default]
    Dark,
    Light,
    System,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(skip_serializing_if = "preferences::is_default")]
    pub paths: PreferencePaths,
    #[serde(skip_serializing_if = "preferences::is_default")]
    pub recording: RecordingDefaults,
    #[serde(skip_serializing_if = "preferences::is_default")]
    pub performance: PerformancePreferences,
    /// `None` follows the operating system language.
    #[serde(deserialize_with = "language_or_system")]
    pub language: Option<Language>,
    pub theme: ThemeChoice,
    /// Whether the tool drawer next to the tool tabs is expanded.
    pub show_tools: bool,
    pub show_properties: bool,
    pub recent_projects: Vec<PathBuf>,
    /// Annotation styles saved by the user.
    pub favorite_annotations: Vec<ct_model::Annotation>,
    #[serde(
        default,
        skip_serializing_if = "crate::shortcuts::ShortcutSettings::is_default"
    )]
    pub shortcuts: crate::shortcuts::ShortcutSettings,
    /// Whether timeline edits snap to edges, markers and the playhead.
    #[serde(skip_serializing_if = "is_true")]
    pub snapping: bool,
    /// Explicit opt-in to checking the Windows release feed once per session.
    #[serde(skip_serializing_if = "preferences::is_default")]
    pub auto_check_updates: bool,
    /// The background removal model file the person set up. Its exact size and
    /// SHA-256 are checked again before each use; the file itself is never managed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_removal_model: Option<PathBuf>,
}

fn is_true(value: &bool) -> bool {
    *value
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            paths: Default::default(),
            recording: Default::default(),
            performance: Default::default(),
            language: None,
            theme: ThemeChoice::Dark,
            show_tools: true,
            show_properties: true,
            recent_projects: Vec::new(),
            favorite_annotations: Vec::new(),
            shortcuts: Default::default(),
            snapping: true,
            auto_check_updates: false,
            background_removal_model: None,
        }
    }
}

impl Settings {
    pub fn recordings_dir(&self) -> PathBuf {
        self.paths.recordings.clone().unwrap_or_else(|| {
            directories::UserDirs::new()
                .and_then(|dirs| dirs.video_dir().map(|dir| dir.join(ct_brand::APP_NAME)))
                .unwrap_or_else(|| std::env::temp_dir().join(ct_brand::APP_ID))
        })
    }

    pub fn media_cache_dir(&self) -> PathBuf {
        self.paths.media_cache.clone().unwrap_or_else(|| {
            app_dirs()
                .map(|dirs| dirs.cache_dir().join("media"))
                .unwrap_or_else(|| std::env::temp_dir().join(ct_brand::APP_ID).join("cache"))
        })
    }

    /// Language actually used for the UI.
    pub fn effective_language(&self) -> Language {
        self.language.unwrap_or_else(Language::detect_system)
    }

    /// Default location of the settings file.
    pub fn default_path() -> Option<PathBuf> {
        app_dirs().map(|dirs| dirs.config_dir().join(SETTINGS_FILE))
    }

    /// Where the product kept its settings under the names it had before, newest first.
    pub fn previous_paths() -> Vec<PathBuf> {
        previous_app_dirs()
            .iter()
            .map(|dirs| dirs.config_dir().join(SETTINGS_FILE))
            .collect()
    }

    /// The settings at `path`. Without a file there, the first readable one of
    /// `previous` (see [`Settings::previous_paths`]) is taken over and saved at `path`,
    /// so the preferences survive a rename of the product; the old file stays.
    pub fn load_or_take_over(path: &Path, previous: &[PathBuf]) -> Option<Self> {
        Self::load_or_take_over_keeping(path, previous).0
    }

    /// [`Settings::load_or_take_over`]. A file at `path` that cannot be read is
    /// copied next to it first, as the defaults replace it on the next save (after
    /// a downgrade or a hand edit, for example); the copy's path is returned too.
    pub fn load_or_take_over_keeping(
        path: &Path,
        previous: &[PathBuf],
    ) -> (Option<Self>, Option<PathBuf>) {
        if path.exists() {
            let settings = Self::load_from(path);
            let kept = settings
                .is_none()
                .then(|| keep_unreadable(path))
                .and_then(|kept| {
                    kept.inspect_err(|err| {
                        log::warn!("could not keep the unreadable settings: {err}");
                    })
                    .ok()
                });
            return (settings, kept);
        }
        let Some((old, settings)) = previous
            .iter()
            .find_map(|old| Some((old, Self::load_from(old)?)))
        else {
            return (None, None);
        };
        log::info!("taking over the settings in {}", old.display());
        if let Err(err) = settings.save_to(path) {
            log::warn!("could not save settings to {}: {err}", path.display());
        }
        (Some(settings), None)
    }

    pub fn load_from(path: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(path).ok()?;
        match serde_json::from_str(&text) {
            Ok(settings) => Some(settings),
            Err(err) => {
                log::warn!("ignoring unreadable settings {}: {err}", path.display());
                None
            }
        }
    }

    /// Writes atomically (temporary file + rename) so a crash never leaves a
    /// truncated settings file behind.
    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        std::fs::create_dir_all(parent)?;
        let json = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        // Failed saves clean up only their own sibling, never a user's .tmp file.
        let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
        temporary.write_all(json.as_bytes())?;
        temporary.as_file().sync_all()?;
        temporary.persist(path).map_err(|error| error.error)?;
        Ok(())
    }

    /// Saves over a file that another running instance may have saved since this
    /// one loaded or saved `base` there, keeping those changes (see
    /// [`Settings::merged_onto`]). Returns the settings saved.
    pub fn save_merged(&self, path: &Path, base: &Settings) -> io::Result<Settings> {
        let merged = self.merged_with_file(path, base);
        merged.save_to(path)?;
        Ok(merged)
    }

    /// These settings [merged onto](Settings::merged_onto) the file at `path`;
    /// without a readable file there, these settings.
    pub fn merged_with_file(&self, path: &Path, base: &Settings) -> Settings {
        match Self::load_from(path) {
            Some(disk) => self.merged_onto(base, &disk),
            None => self.clone(),
        }
    }

    /// Three-way merge with `disk`, the saved file, where `base` is what this
    /// instance last loaded or saved. A setting changed here since `base` keeps
    /// this value; any other one takes the file's, so another instance's change
    /// (or removal) survives. Projects opened in both stay recent, these first.
    pub fn merged_onto(&self, base: &Settings, disk: &Settings) -> Settings {
        fn pick<T: PartialEq + Clone>(ours: &T, base: &T, disk: &T) -> T {
            if ours != base {
                ours.clone()
            } else {
                disk.clone()
            }
        }
        // No `..` rest: a new setting must decide how it is merged.
        let mut merged = Settings {
            paths: pick(&self.paths, &base.paths, &disk.paths),
            recording: pick(&self.recording, &base.recording, &disk.recording),
            // Field by field: another instance's independent performance
            // preference (for example the automatic proxy opt-in) survives.
            performance: PerformancePreferences {
                preview_quality: pick(
                    &self.performance.preview_quality,
                    &base.performance.preview_quality,
                    &disk.performance.preview_quality,
                ),
                filmstrips: pick(
                    &self.performance.filmstrips,
                    &base.performance.filmstrips,
                    &disk.performance.filmstrips,
                ),
                cache_limit_mib: pick(
                    &self.performance.cache_limit_mib,
                    &base.performance.cache_limit_mib,
                    &disk.performance.cache_limit_mib,
                ),
                auto_preview_proxies: pick(
                    &self.performance.auto_preview_proxies,
                    &base.performance.auto_preview_proxies,
                    &disk.performance.auto_preview_proxies,
                ),
            },
            language: pick(&self.language, &base.language, &disk.language),
            theme: pick(&self.theme, &base.theme, &disk.theme),
            show_tools: pick(&self.show_tools, &base.show_tools, &disk.show_tools),
            show_properties: pick(
                &self.show_properties,
                &base.show_properties,
                &disk.show_properties,
            ),
            recent_projects: pick(
                &self.recent_projects,
                &base.recent_projects,
                &disk.recent_projects,
            ),
            favorite_annotations: pick(
                &self.favorite_annotations,
                &base.favorite_annotations,
                &disk.favorite_annotations,
            ),
            shortcuts: pick(&self.shortcuts, &base.shortcuts, &disk.shortcuts),
            snapping: pick(&self.snapping, &base.snapping, &disk.snapping),
            auto_check_updates: pick(
                &self.auto_check_updates,
                &base.auto_check_updates,
                &disk.auto_check_updates,
            ),
            background_removal_model: pick(
                &self.background_removal_model,
                &base.background_removal_model,
                &disk.background_removal_model,
            ),
        };
        if self.recent_projects != base.recent_projects {
            for path in &disk.recent_projects {
                if !base.recent_projects.contains(path) && !merged.recent_projects.contains(path) {
                    merged.recent_projects.push(path.clone());
                }
            }
            merged.recent_projects.truncate(MAX_RECENT);
        }
        merged
    }

    /// Moves `path` to the front of the recent-projects list.
    pub fn push_recent(&mut self, path: PathBuf) {
        self.recent_projects.retain(|p| {
            // Older sessions could store the relative spelling used at startup.
            let same_relative = path.is_absolute()
                && p.is_relative()
                && std::path::absolute(p).is_ok_and(|absolute| absolute == path);
            p != &path && !same_relative
        });
        self.recent_projects.insert(0, path);
        self.recent_projects.truncate(MAX_RECENT);
    }
}

/// Copies an unreadable settings file next to it (`settings.unreadable.json`).
/// An earlier copy with other content is never replaced; the same content is
/// kept once.
fn keep_unreadable(path: &Path) -> io::Result<PathBuf> {
    let bytes = std::fs::read(path)?;
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let extension = path.extension().unwrap_or_default().to_string_lossy();
    for attempt in 1..=100 {
        let suffix = if attempt == 1 {
            String::new()
        } else {
            format!("-{attempt}")
        };
        let kept = parent.join(format!("{stem}.unreadable{suffix}.{extension}"));
        match std::fs::read(&kept) {
            Ok(existing) if existing == bytes => return Ok(kept),
            Ok(_) => continue,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
        temporary.write_all(&bytes)?;
        temporary.as_file().sync_all()?;
        match temporary.persist_noclobber(&kept) {
            Ok(_) => return Ok(kept),
            Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.error),
        }
    }
    Err(io::Error::other("too many kept settings files"))
}

/// Reads the saved language. A language this version does not know (one that a newer
/// version added, such as a further right-to-left language) follows the operating
/// system language instead of making the whole settings file unreadable.
fn language_or_system<'de, D>(deserializer: D) -> Result<Option<Language>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(value.and_then(|value| match Language::deserialize(&value) {
        Ok(language) => Some(language),
        Err(error) => {
            log::warn!(
                "unknown UI language {value} in the settings ({error}); following the system language"
            );
            None
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ct-settings-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("settings.json")
    }

    #[test]
    fn roundtrip() {
        let path = temp_file("roundtrip");
        let mut settings = Settings {
            language: Some(Language::Russian),
            theme: ThemeChoice::Light,
            show_tools: false,
            auto_check_updates: true,
            ..Settings::default()
        };
        settings.push_recent(PathBuf::from("a.ctproj"));
        settings.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path), Some(settings));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn arabic_is_saved_and_an_unknown_language_follows_the_system() {
        let path = temp_file("languages");
        let arabic = Settings {
            language: Some(Language::Arabic),
            theme: ThemeChoice::Light,
            ..Settings::default()
        };
        arabic.save_to(&path).unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains(r#""language": "Arabic""#), "{written}");
        assert_eq!(Settings::load_from(&path), Some(arabic));

        // A newer version's language keeps every other setting of the file.
        std::fs::write(
            &path,
            r#"{"language":"Bengali","theme":"Light","show_tools":false}"#,
        )
        .unwrap();
        let (settings, kept) = Settings::load_or_take_over_keeping(&path, &[]);
        let settings = settings.expect("the file stays readable");
        assert_eq!(kept, None, "nothing needs to be kept aside");
        assert_eq!(settings.language, None);
        assert_eq!(settings.theme, ThemeChoice::Light);
        assert!(!settings.show_tools);
        for value in ["null", "42", r#"{"x":1}"#] {
            let parsed: Settings =
                serde_json::from_str(&format!(r#"{{"language":{value},"theme":"Light"}}"#))
                    .unwrap();
            assert_eq!(parsed.language, None, "{value}");
            assert_eq!(parsed.theme, ThemeChoice::Light, "{value}");
        }
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn missing_and_unknown_fields_are_tolerated() {
        let parsed: Settings =
            serde_json::from_str(r#"{"theme":"Light","future_field":1}"#).unwrap();
        assert_eq!(parsed.theme, ThemeChoice::Light);
        assert!(!parsed.auto_check_updates);
        assert!(parsed.show_properties);
        assert_eq!(parsed.language, None);
    }

    #[test]
    fn corrupt_file_yields_none() {
        let path = temp_file("corrupt");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "{ not json").unwrap();
        assert_eq!(Settings::load_from(&path), None);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn settings_under_an_earlier_name_are_taken_over() {
        let path = temp_file("renamed");
        let (unreadable, old) = (temp_file("renamed-corrupt"), temp_file("renamed-old"));
        std::fs::create_dir_all(unreadable.parent().unwrap()).unwrap();
        std::fs::write(&unreadable, "{ not json").unwrap();
        let earlier = Settings {
            language: Some(Language::German),
            show_tools: false,
            ..Settings::default()
        };
        earlier.save_to(&old).unwrap();
        let previous = [
            temp_file("renamed-missing"),
            unreadable.clone(),
            old.clone(),
        ];
        assert_eq!(Settings::load_or_take_over(&path, &[]), None, "nothing yet");
        // The first readable one counts, and it is saved under the new name.
        assert_eq!(
            Settings::load_or_take_over(&path, &previous),
            Some(earlier.clone())
        );
        assert_eq!(Settings::load_from(&path), Some(earlier.clone()));
        assert!(old.exists(), "older versions keep theirs");
        // From then on the new file counts.
        let changed = Settings {
            theme: ThemeChoice::Light,
            ..earlier
        };
        changed.save_to(&path).unwrap();
        assert_eq!(Settings::load_or_take_over(&path, &previous), Some(changed));
        for file in [&path, &unreadable, &old] {
            let _ = std::fs::remove_dir_all(file.parent().unwrap());
        }
    }

    #[test]
    fn unreadable_settings_are_kept_before_defaults_replace_them() {
        let path = temp_file("unreadable");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        // One unknown value (a newer version's theme, a typo) fails the file.
        let original = br#"{"language":"German","theme":"Klingon"}"#;
        std::fs::write(&path, original).unwrap();
        let (settings, kept) = Settings::load_or_take_over_keeping(&path, &[]);
        assert_eq!(settings, None);
        let kept = kept.expect("a copy is kept");
        assert_eq!(kept.parent(), path.parent());
        assert_eq!(std::fs::read(&kept).unwrap(), original);
        // The first save of the defaults leaves the copy alone.
        Settings::default().save_to(&path).unwrap();
        assert_eq!(std::fs::read(&kept).unwrap(), original);
        // The same content is kept once; other content never replaces a copy.
        std::fs::write(&path, original).unwrap();
        assert_eq!(
            Settings::load_or_take_over_keeping(&path, &[]).1.as_ref(),
            Some(&kept)
        );
        std::fs::write(&path, "{ not json").unwrap();
        let other = Settings::load_or_take_over_keeping(&path, &[]).1.unwrap();
        assert_ne!(other, kept);
        assert_eq!(std::fs::read(&other).unwrap(), b"{ not json");
        assert_eq!(std::fs::read(&kept).unwrap(), original);
        // Readable settings keep nothing.
        Settings::default().save_to(&path).unwrap();
        assert_eq!(
            Settings::load_or_take_over_keeping(&path, &[]),
            (Some(Settings::default()), None)
        );
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn saving_keeps_what_another_instance_saved_meanwhile() {
        use crate::ui::annotations::{Category, presets};
        let path = temp_file("instances");
        let favorite = presets(Category::Shapes)[0].clone();
        let mut shared = Settings::default();
        shared.push_recent(PathBuf::from("shared.ctproj"));
        shared.favorite_annotations.push(favorite.clone());
        shared.save_to(&path).unwrap();
        // Two running instances loaded the same file.
        let mut a = Settings::load_from(&path).unwrap();
        let mut b = a.clone();
        let (base_a, base_b) = (a.clone(), b.clone());

        // A removes the favorite, adds another one and opens a project.
        a.favorite_annotations = vec![presets(Category::Shapes)[1].clone()];
        a.push_recent(PathBuf::from("a.ctproj"));
        let saved_a = a.save_merged(&path, &base_a).unwrap();
        assert_eq!(saved_a, a, "nothing changed elsewhere yet");

        // B, with its stale copy, opens another project and changes the theme.
        b.push_recent(PathBuf::from("b.ctproj"));
        b.theme = ThemeChoice::Light;
        let saved_b = b.save_merged(&path, &base_b).unwrap();
        let file = Settings::load_from(&path).unwrap();
        assert_eq!(file, saved_b);
        assert_eq!(file.favorite_annotations, a.favorite_annotations);
        assert_eq!(file.theme, ThemeChoice::Light);
        assert_eq!(
            file.recent_projects,
            ["b.ctproj", "shared.ctproj", "a.ctproj"].map(PathBuf::from),
            "both opened projects stay recent, the saving instance's first"
        );

        // A's next save, based on what it saved last, keeps all of B's changes.
        let base_a = saved_a.clone();
        let mut a = saved_a;
        a.show_tools = false;
        let saved = a.save_merged(&path, &base_a).unwrap();
        assert_eq!(saved.theme, ThemeChoice::Light);
        assert_eq!(saved.recent_projects, file.recent_projects);
        assert_eq!(saved.favorite_annotations, a.favorite_annotations);
        assert!(!saved.show_tools);
        assert_eq!(Settings::load_from(&path), Some(saved));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn automatic_preview_proxies_default_off_and_merge_field_by_field() {
        // The default and every older file without the field keep it off; the
        // default is not written, so older builds read unchanged files.
        assert!(!Settings::default().performance.auto_preview_proxies);
        let older: Settings =
            serde_json::from_str(r#"{"performance":{"filmstrips":false}}"#).unwrap();
        assert!(!older.performance.auto_preview_proxies);
        assert!(!older.performance.filmstrips);
        let written = serde_json::to_string(&Settings::default()).unwrap();
        assert!(!written.contains("auto_preview_proxies"));
        let mut on = Settings::default();
        on.performance.auto_preview_proxies = true;
        let written = serde_json::to_string(&on).unwrap();
        assert!(written.contains(r#""auto_preview_proxies":true"#));
        assert_eq!(serde_json::from_str::<Settings>(&written).unwrap(), on);

        // Another instance switched it on while this one changed a neighbour.
        let base = Settings::default();
        let mut ours = base.clone();
        ours.performance.preview_quality = PreviewQuality::Half;
        let mut disk = base.clone();
        disk.performance.auto_preview_proxies = true;
        let merged = ours.merged_onto(&base, &disk);
        assert!(merged.performance.auto_preview_proxies);
        assert_eq!(merged.performance.preview_quality, PreviewQuality::Half);
        // This instance switched it on; the other one's cache change stays too.
        let mut ours = base.clone();
        ours.performance.auto_preview_proxies = true;
        let mut disk = base.clone();
        disk.performance.cache_limit_mib = 0;
        let merged = ours.merged_onto(&base, &disk);
        assert!(merged.performance.auto_preview_proxies);
        assert_eq!(merged.performance.cache_limit_mib, 0);
        // Unchanged here, switched off elsewhere: the file's value wins.
        let mut disk = on.clone();
        disk.performance.auto_preview_proxies = false;
        assert!(!on.merged_onto(&on, &disk).performance.auto_preview_proxies);
        // Through the file, as two running instances save.
        let path = temp_file("automatic-proxies");
        base.save_to(&path).unwrap();
        let mut a = base.clone();
        a.performance.auto_preview_proxies = true;
        a.save_merged(&path, &base).unwrap();
        let mut b = base.clone();
        b.theme = ThemeChoice::Light;
        let saved = b.save_merged(&path, &base).unwrap();
        assert!(saved.performance.auto_preview_proxies);
        assert_eq!(saved.theme, ThemeChoice::Light);
        assert_eq!(Settings::load_from(&path), Some(saved));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn previous_settings_paths_differ_from_the_current_one() {
        let previous = Settings::previous_paths();
        assert_eq!(previous.len(), ct_brand::PREVIOUS_NAMES.len());
        if let Some(current) = Settings::default_path() {
            assert!(!previous.contains(&current));
        }
    }

    #[test]
    fn recent_list_is_deduplicated_and_bounded() {
        let mut s = Settings::default();
        for i in 0..15 {
            s.push_recent(PathBuf::from(format!("{i}.ctproj")));
        }
        s.push_recent(PathBuf::from("12.ctproj"));
        assert_eq!(s.recent_projects.len(), MAX_RECENT);
        assert_eq!(s.recent_projects[0], PathBuf::from("12.ctproj"));
        assert_eq!(
            s.recent_projects
                .iter()
                .filter(|p| p.as_path() == Path::new("12.ctproj"))
                .count(),
            1
        );
    }
}
