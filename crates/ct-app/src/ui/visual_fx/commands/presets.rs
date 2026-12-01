use super::FxKind;
use ct_i18n::tr;
use ct_model::effects::{DeviceKind, MaskShape, VisualEffects};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    KeyGreen,
    KeyBlue,
    MaskRectangle,
    MaskEllipse,
    MaskNormal,
    MaskInverted,
    FreezeRectangle,
    FreezeEllipse,
    Laptop,
    Monitor,
    Phone,
    Tablet,
    Browser,
    DeviceLight,
    DeviceDark,
}

impl Preset {
    pub fn id(self) -> &'static str {
        match self {
            Self::KeyGreen => "chroma.green",
            Self::KeyBlue => "chroma.blue",
            Self::MaskRectangle => "mask.rectangle",
            Self::MaskEllipse => "mask.ellipse",
            Self::MaskNormal => "mask.normal",
            Self::MaskInverted => "mask.inverted",
            Self::FreezeRectangle => "freeze.rectangle",
            Self::FreezeEllipse => "freeze.ellipse",
            Self::Laptop => "device.laptop",
            Self::Monitor => "device.monitor",
            Self::Phone => "device.phone",
            Self::Tablet => "device.tablet",
            Self::Browser => "device.browser",
            Self::DeviceLight => "device.light",
            Self::DeviceDark => "device.dark",
        }
    }
    pub fn label(self) -> String {
        let (effect, value) = match self {
            Self::KeyGreen => ("visual-fx-chroma-key", "fx-key-green"),
            Self::KeyBlue => ("visual-fx-chroma-key", "fx-key-blue"),
            Self::MaskRectangle => ("visual-fx-mask", "shape-rectangle"),
            Self::MaskEllipse => ("visual-fx-mask", "shape-ellipse"),
            Self::MaskNormal => ("visual-fx-mask", "palette-visual-normal"),
            Self::MaskInverted => ("visual-fx-mask", "fx-invert"),
            Self::FreezeRectangle => ("visual-fx-freeze", "shape-rectangle"),
            Self::FreezeEllipse => ("visual-fx-freeze", "shape-ellipse"),
            Self::Laptop => ("visual-fx-device-frame", "fx-device-laptop"),
            Self::Monitor => ("visual-fx-device-frame", "fx-device-monitor"),
            Self::Phone => ("visual-fx-device-frame", "fx-device-phone"),
            Self::Tablet => ("visual-fx-device-frame", "fx-device-tablet"),
            Self::Browser => ("visual-fx-device-frame", "fx-device-browser"),
            Self::DeviceLight => ("visual-fx-device-frame", "fx-finish-light"),
            Self::DeviceDark => ("visual-fx-device-frame", "fx-finish-dark"),
        };
        ct_i18n::tr!(
            "palette-named-command",
            category = tr(effect),
            name = tr(value)
        )
    }
    pub fn kind(self) -> FxKind {
        match self {
            Self::KeyGreen | Self::KeyBlue => FxKind::ChromaKey,
            Self::MaskRectangle | Self::MaskEllipse | Self::MaskNormal | Self::MaskInverted => {
                FxKind::Mask
            }
            Self::FreezeRectangle | Self::FreezeEllipse => FxKind::FreezeRegion,
            _ => FxKind::DeviceFrame,
        }
    }
    pub fn device(kind: DeviceKind) -> Self {
        match kind {
            DeviceKind::Laptop => Self::Laptop,
            DeviceKind::Monitor => Self::Monitor,
            DeviceKind::Phone => Self::Phone,
            DeviceKind::Tablet => Self::Tablet,
            DeviceKind::Browser => Self::Browser,
        }
    }
    pub fn shape(freeze: bool, shape: MaskShape) -> Self {
        match (freeze, shape) {
            (false, MaskShape::Rectangle) => Self::MaskRectangle,
            (false, MaskShape::Ellipse) => Self::MaskEllipse,
            (true, MaskShape::Rectangle) => Self::FreezeRectangle,
            (true, MaskShape::Ellipse) => Self::FreezeEllipse,
        }
    }
    pub fn apply(self, effects: &mut VisualEffects) {
        match self {
            Self::KeyGreen | Self::KeyBlue => {
                if let Some(key) = &mut effects.chroma_key {
                    key.color = if self == Self::KeyGreen {
                        [0, 177, 64]
                    } else {
                        [0, 71, 187]
                    };
                }
            }
            Self::MaskRectangle | Self::MaskEllipse => {
                if let Some(mask) = &mut effects.mask {
                    mask.shape = if self == Self::MaskRectangle {
                        MaskShape::Rectangle
                    } else {
                        MaskShape::Ellipse
                    };
                }
            }
            Self::MaskNormal | Self::MaskInverted => {
                if let Some(mask) = &mut effects.mask {
                    mask.invert = self == Self::MaskInverted;
                }
            }
            Self::FreezeRectangle | Self::FreezeEllipse => {
                if let Some(region) = &mut effects.freeze {
                    region.shape = if self == Self::FreezeRectangle {
                        MaskShape::Rectangle
                    } else {
                        MaskShape::Ellipse
                    };
                }
            }
            _ => {
                if let Some(frame) = &mut effects.device_frame {
                    match self {
                        Self::DeviceLight | Self::DeviceDark => {
                            frame.light = self == Self::DeviceLight
                        }
                        Self::Laptop => frame.kind = DeviceKind::Laptop,
                        Self::Monitor => frame.kind = DeviceKind::Monitor,
                        Self::Phone => frame.kind = DeviceKind::Phone,
                        Self::Tablet => frame.kind = DeviceKind::Tablet,
                        Self::Browser => frame.kind = DeviceKind::Browser,
                        _ => unreachable!("device preset"),
                    }
                }
            }
        }
    }
}
