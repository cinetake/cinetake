//! Procedural background clips as compositor content.

use ct_model::{Background, BackgroundKind, Time};
use ct_render::{Procedural, ProceduralKind};

/// The compositor content of `background` at `time` into its clip (the clip's own
/// time, which carries on across splits).
pub fn procedural(background: &Background, time: Time) -> Procedural {
    let kind = match background.kind {
        BackgroundKind::Gradient => ProceduralKind::Gradient,
        BackgroundKind::Radial => ProceduralKind::Radial,
        BackgroundKind::Flow => ProceduralKind::Flow,
        BackgroundKind::Waves => ProceduralKind::Waves,
        BackgroundKind::Stripes => ProceduralKind::Stripes,
        BackgroundKind::Bokeh => ProceduralKind::Bokeh,
    };
    Procedural {
        kind,
        colors: background.colors.map(|c| c.map(|v| v as f32 / 255.0)),
        time: time.as_seconds() as f32,
        speed: background.speed.max(0.0),
        scale: background.scale.max(0.05),
        angle: background.angle,
    }
}
