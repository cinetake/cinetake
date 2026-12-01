use super::{
    ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings, LatestFrame,
    MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
};
use crate::ScreenCadence;
use windows_capture::settings::GraphicsCaptureItemType;

pub(super) fn capture_settings<T: TryInto<GraphicsCaptureItemType>>(
    target: T,
    flags: (LatestFrame, Option<[u32; 4]>),
    interval: MinimumUpdateIntervalSettings,
) -> Settings<(LatestFrame, Option<[u32; 4]>), T> {
    Settings::new(
        target,
        CursorCaptureSettings::WithoutCursor,
        DrawBorderSettings::WithoutBorder,
        SecondaryWindowSettings::Default,
        interval,
        DirtyRegionSettings::Default,
        ColorFormat::Bgra8,
        flags,
    )
}

pub(super) fn rate_request(
    fps: Option<u32>,
    supported: impl FnOnce() -> Option<bool>,
) -> (MinimumUpdateIntervalSettings, ScreenCadence) {
    let Some(fps) = fps.filter(|&fps| fps == crate::HIGH_OUTPUT_FPS) else {
        return (
            MinimumUpdateIntervalSettings::Default,
            ScreenCadence::Default,
        );
    };
    if supported() != Some(true) {
        return (
            MinimumUpdateIntervalSettings::Default,
            ScreenCadence::OutputOnly(fps),
        );
    }
    // WinRT represents this throttle in 100 ns ticks. Round down so the
    // requested minimum does not exceed one output period.
    let ticks = 10_000_000 / u64::from(fps);
    (
        MinimumUpdateIntervalSettings::Custom(std::time::Duration::from_nanos(100 * ticks)),
        ScreenCadence::Requested(fps),
    )
}

#[cfg(test)]
mod rate_request_cases {
    use super::*;

    #[test]
    fn high_rate_plans_the_real_capture_setting_and_reports_request_only() {
        let (setting, status) = rate_request(Some(120), || Some(true));
        assert_eq!(
            setting,
            MinimumUpdateIntervalSettings::Custom(std::time::Duration::from_nanos(8_333_300))
        );
        assert_eq!(status, ScreenCadence::Requested(120));
    }

    #[test]
    fn absent_or_unknown_property_uses_backend_default_without_claiming_high_input() {
        for support in [Some(false), None] {
            let (setting, status) = rate_request(Some(120), || support);
            assert_eq!(setting, MinimumUpdateIntervalSettings::Default);
            assert_eq!(status, ScreenCadence::OutputOnly(120));
        }
    }

    #[test]
    fn legacy_and_other_programmatic_rates_keep_default_without_an_extra_native_query() {
        assert_eq!(
            rate_request(None, || panic!("legacy start probed")),
            (
                MinimumUpdateIntervalSettings::Default,
                ScreenCadence::Default
            )
        );
        for fps in [1, 15, 24, 30, 60, 90, 119, 121, 240] {
            let (setting, status) = rate_request(Some(fps), || panic!("unexpected probe at {fps}"));
            assert_eq!(setting, MinimumUpdateIntervalSettings::Default);
            assert_eq!(status, ScreenCadence::Default);
        }
    }
}

#[cfg(test)]
mod settings_routing_cases {
    use super::*;
    use std::{
        sync::{Arc, Mutex},
        time::Duration,
    };
    use windows_capture::settings::GraphicsCaptureItemType;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    struct InertTarget;

    impl TryFrom<InertTarget> for GraphicsCaptureItemType {
        type Error = &'static str;

        fn try_from(_: InertTarget) -> Result<Self, Self::Error> {
            panic!("settings construction must not open or convert this target")
        }
    }

    #[test]
    fn common_capture_constructor_sends_the_chosen_interval_to_the_real_settings() {
        let latest: LatestFrame = Arc::new(Mutex::new(None));
        let crop = Some([5, 7, 100, 200]);
        let interval = MinimumUpdateIntervalSettings::Custom(Duration::from_nanos(8_333_300));
        let settings = capture_settings(InertTarget, (latest.clone(), crop), interval);
        assert_eq!(
            settings.minimum_update_interval(),
            MinimumUpdateIntervalSettings::Custom(Duration::from_nanos(8_333_300))
        );
        assert_eq!(settings.item(), &InertTarget);
        assert!(Arc::ptr_eq(&settings.flags().0, &latest));
        assert_eq!(settings.flags().1, crop);
        assert_eq!(
            settings.cursor_capture(),
            CursorCaptureSettings::WithoutCursor
        );
        assert_eq!(settings.draw_border(), DrawBorderSettings::WithoutBorder);
        assert_eq!(
            settings.secondary_window(),
            SecondaryWindowSettings::Default
        );
        assert_eq!(settings.dirty_region(), DirtyRegionSettings::Default);
        assert_eq!(settings.color_format(), ColorFormat::Bgra8);
    }
}
