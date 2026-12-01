//! Portable recording defaults and effective application resource limits.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PreferencePaths {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recordings: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_cache: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RecordingSource {
    #[default]
    Display,
    Window,
    Region,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CameraSize {
    #[default]
    Automatic,
    DeviceDefault,
    Size {
        width: u32,
        height: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecordingDefaults {
    pub source: RecordingSource,
    /// Native display device ID. Legacy friendly names resolve only if unique.
    pub monitor: Option<String>,
    pub region: [u32; 4],
    pub fps: u32,
    pub microphone: bool,
    /// None follows the default input device; Some requires this exact device.
    pub microphone_name: Option<String>,
    pub system_audio: bool,
    pub keystrokes: bool,
    pub countdown: bool,
    /// Allow countdown and recording controls to appear in remote screen sharing.
    pub remote_visible: bool,
    pub hardware: bool,
    pub camera: bool,
    pub camera_id: Option<String>,
    pub camera_size: CameraSize,
}

impl Default for RecordingDefaults {
    fn default() -> Self {
        Self {
            source: RecordingSource::Display,
            monitor: None,
            region: [0, 0, 1920, 1080],
            fps: 30,
            microphone: true,
            microphone_name: None,
            system_audio: true,
            keystrokes: false,
            countdown: true,
            remote_visible: false,
            hardware: true,
            camera: false,
            camera_id: None,
            camera_size: CameraSize::Automatic,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PreviewQuality {
    #[default]
    Full,
    Half,
    Quarter,
}

impl PreviewQuality {
    pub fn target(self, pixels: [u32; 2]) -> [u32; 2] {
        let divisor = match self {
            Self::Full => 1,
            Self::Half => 2,
            Self::Quarter => 4,
        };
        pixels.map(|value| value.div_ceil(divisor).max(1))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PerformancePreferences {
    pub preview_quality: PreviewQuality,
    pub filmstrips: bool,
    /// Zero disables persistent storage. Memory caches remain bounded separately.
    pub cache_limit_mib: u32,
    /// Opt-in: queue a default-profile preview proxy for each newly imported
    /// heavy video (see `crate::proxies::is_heavy_video`) once it is probed.
    /// Off by default; missing in older settings files means off.
    pub auto_preview_proxies: bool,
}

impl Default for PerformancePreferences {
    fn default() -> Self {
        Self {
            preview_quality: PreviewQuality::Full,
            filmstrips: true,
            cache_limit_mib: 512,
            auto_preview_proxies: false,
        }
    }
}

pub fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    value == &T::default()
}

/// An explicit device never falls back to a different one when disconnected.
pub fn resolve_device(requested: Option<&str>, available: &[String]) -> Option<String> {
    match requested {
        Some(name) => available
            .iter()
            .find(|candidate| candidate.as_str() == name)
            .cloned(),
        None => available.first().cloned(),
    }
}

impl RecordingDefaults {
    pub const FRAME_RATES: [u32; 5] = [15, 24, 30, 60, ct_capture::HIGH_OUTPUT_FPS];

    pub fn valid(&self) -> bool {
        Self::FRAME_RATES.contains(&self.fps)
            && self.region.iter().all(|value| *value <= 16384)
            && self.region[2] > 0
            && self.region[3] > 0
            && match self.camera_size {
                CameraSize::Size { width, height } => {
                    (1..=16384).contains(&width) && (1..=16384).contains(&height)
                }
                _ => true,
            }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_explicit_devices_never_choose_another_device() {
        let devices = vec!["Present".into()];
        assert_eq!(resolve_device(Some("Missing"), &devices), None);
        assert_eq!(resolve_device(None, &devices), Some("Present".into()));
        assert_eq!(
            resolve_device(Some("Present"), &devices),
            Some("Present".into())
        );
    }
    #[test]
    fn quality_changes_only_requested_pixels_and_never_produces_zero() {
        assert_eq!(PreviewQuality::Full.target([1920, 1080]), [1920, 1080]);
        assert_eq!(PreviewQuality::Half.target([1920, 1080]), [960, 540]);
        assert_eq!(PreviewQuality::Quarter.target([1921, 1081]), [481, 271]);
        assert_eq!(PreviewQuality::Quarter.target([0, 1]), [1, 1]);
    }
}
