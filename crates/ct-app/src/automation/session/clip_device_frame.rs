//! Static saved generic-frame metadata, independent of hardware/style eligibility.
use super::{ClipDeviceFrame, ClipDeviceKind};
use ct_model::{Clip, effects::DeviceKind};

pub(super) fn inspect(clip: &Clip) -> ClipDeviceFrame {
    clip.effects
        .device_frame
        .as_ref()
        .map_or(ClipDeviceFrame::None {}, |saved| ClipDeviceFrame::Saved {
            kind: match saved.kind {
                DeviceKind::Laptop => ClipDeviceKind::Laptop,
                DeviceKind::Monitor => ClipDeviceKind::Monitor,
                DeviceKind::Phone => ClipDeviceKind::Phone,
                DeviceKind::Tablet => ClipDeviceKind::Tablet,
                DeviceKind::Browser => ClipDeviceKind::Browser,
            },
            light: saved.light,
        })
}

#[cfg(test)]
#[path = "clip_device_frame/tests.rs"]
mod tests;
