use ct_engine::composition::fitted_size;
use ct_model::timed_layout::{Aspect, CameraShape, Options, Preset, Role};

use super::Error;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Geometry {
    pub position: [f32; 2],
    pub scale: f32,
    pub opacity: f32,
    pub crop: [f32; 4],
}

#[derive(Clone, Copy)]
struct Box2 {
    center: [f64; 2],
    size: [f64; 2],
}

fn viewport(canvas: [u32; 2], options: &Options) -> Result<Box2, Error> {
    if canvas.contains(&0)
        || !options.padding.is_finite()
        || !(0.0..=0.2).contains(&options.padding)
    {
        return Err(Error::InvalidOptions);
    }
    let [cw, ch] = canvas.map(f64::from);
    let ratio = match options.aspect {
        Aspect::Canvas => cw / ch,
        Aspect::Landscape => 16.0 / 9.0,
        Aspect::Portrait => 9.0 / 16.0,
        Aspect::Square => 1.0,
    };
    let width = cw.min(ch * ratio);
    let height = ch.min(cw / ratio);
    let inset = 1.0 - 2.0 * f64::from(options.padding);
    Ok(Box2 {
        center: [0.0; 2],
        size: [width * inset, height * inset],
    })
}

pub(super) fn camera_crop(natural: [u32; 2], options: &Options) -> Result<[f32; 4], Error> {
    let mut crop = options.camera_crop;
    validate_crop(crop)?;
    if options.camera_shape == CameraShape::Circle {
        let [w, h] = natural.map(f64::from);
        if w == 0.0 || h == 0.0 {
            return Err(Error::MissingVisual);
        }
        let retained = [
            w * (1.0 - f64::from(crop[0]) - f64::from(crop[2])),
            h * (1.0 - f64::from(crop[1]) - f64::from(crop[3])),
        ];
        let side = retained[0].min(retained[1]);
        let horizontal = (retained[0] - side) / (2.0 * w);
        let vertical = (retained[1] - side) / (2.0 * h);
        crop[0] += horizontal as f32;
        crop[2] += horizontal as f32;
        crop[1] += vertical as f32;
        crop[3] += vertical as f32;
        validate_crop(crop)?;
    }
    Ok(crop)
}

pub(super) fn validate_crop(crop: [f32; 4]) -> Result<(), Error> {
    if crop
        .iter()
        .any(|value| !value.is_finite() || !(0.0..=0.95).contains(value))
        || 1.0 - crop[0] - crop[2] < 0.001
        || 1.0 - crop[1] - crop[3] < 0.001
    {
        Err(Error::InvalidOptions)
    } else {
        Ok(())
    }
}

pub(super) fn geometry(
    canvas: [u32; 2],
    natural: [u32; 2],
    role: Role,
    preset: Preset,
    options: &Options,
) -> Result<Geometry, Error> {
    if natural.contains(&0) {
        return Err(Error::MissingVisual);
    }
    let area = viewport(canvas, options)?;
    let [w, h] = area.size;
    let gap = (w.min(h) * 0.025).min(w.min(h) / 4.0);
    let screen = role == Role::Screen;
    let mut target = area;
    let mut opacity = 1.0;
    match preset {
        Preset::PictureInPicture if !screen => {
            target.size = [w * 0.28, h * 0.35];
            target.center = [
                w / 2.0 - gap - target.size[0] / 2.0,
                h / 2.0 - gap - target.size[1] / 2.0,
            ];
        }
        Preset::SideBySide => {
            target.size = [(w - gap) / 2.0, h];
            target.center[0] = (target.size[0] + gap) / 2.0 * if screen { -1.0 } else { 1.0 };
        }
        Preset::TopBottom => {
            target.size = [w, (h - gap) / 2.0];
            target.center[1] = (target.size[1] + gap) / 2.0 * if screen { -1.0 } else { 1.0 };
        }
        Preset::ScreenOnly if !screen => opacity = 0.0,
        Preset::CameraOnly if screen => opacity = 0.0,
        _ => {}
    }
    let crop = if screen {
        options.screen_crop
    } else {
        camera_crop(natural, options)?
    };
    validate_crop(crop)?;
    let fitted = fitted_size(natural, canvas).map(f64::from);
    let visible = [
        fitted[0] * (1.0 - f64::from(crop[0]) - f64::from(crop[2])),
        fitted[1] * (1.0 - f64::from(crop[1]) - f64::from(crop[3])),
    ];
    let scale = (target.size[0] / visible[0]).min(target.size[1] / visible[1]);
    let offset = if screen {
        options.screen_offset
    } else {
        options.camera_offset
    };
    // Renderer crop moves the visible center by full_size*(left-right)/2.
    // Counter that shift to put the actual visible content in the target box.
    let position = [
        target.center[0] + f64::from(offset[0]) * f64::from(canvas[0])
            - fitted[0] * scale * f64::from(crop[0] - crop[2]) / 2.0,
        target.center[1] + f64::from(offset[1]) * f64::from(canvas[1])
            - fitted[1] * scale * f64::from(crop[1] - crop[3]) / 2.0,
    ];
    if !scale.is_finite()
        || scale <= 0.0
        || scale > f64::from(f32::MAX)
        || position
            .iter()
            .any(|value| !value.is_finite() || value.abs() > f64::from(f32::MAX))
    {
        return Err(Error::InvalidOptions);
    }
    Ok(Geometry {
        position: position.map(|value| value as f32),
        scale: scale as f32,
        opacity,
        crop,
    })
}
