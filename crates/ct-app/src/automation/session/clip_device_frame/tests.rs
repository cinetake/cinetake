//! Read-only finite-free metadata, including slots on unsupported source kinds.
use super::*;
use ct_model::{ClipSource, MediaId, Time, effects::DeviceFrame};

#[test]
fn device_frame_raw_read_keeps_absence_all_saved_kinds_and_light_without_source_claims() {
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(1000),
        ClipSource::Media {
            media: MediaId(7),
            video_stream: None,
            audio_stream: Some(3),
        },
        Time::ZERO,
        Some(Time::from_millis(2000)),
    );
    assert_eq!(inspect(&clip), ClipDeviceFrame::None {});
    for (kind, dto) in [
        (DeviceKind::Laptop, ClipDeviceKind::Laptop),
        (DeviceKind::Monitor, ClipDeviceKind::Monitor),
        (DeviceKind::Phone, ClipDeviceKind::Phone),
        (DeviceKind::Tablet, ClipDeviceKind::Tablet),
        (DeviceKind::Browser, ClipDeviceKind::Browser),
    ] {
        clip.effects.device_frame = Some(DeviceFrame { kind, light: true });
        assert_eq!(
            inspect(&clip),
            ClipDeviceFrame::Saved {
                kind: dto,
                light: true
            }
        );
    }
    clip.effects.device_frame = Some(DeviceFrame::default());
    assert_eq!(
        inspect(&clip),
        ClipDeviceFrame::Saved {
            kind: ClipDeviceKind::Laptop,
            light: false
        }
    );
    assert!(clip.effects.device_frame.is_some());
}
