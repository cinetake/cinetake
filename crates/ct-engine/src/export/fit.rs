//! Export framing keeps the complete composition, including backdrop effects,
//! inside one uniformly transformed canvas. Letterboxes use the project background.

use super::OutputFit;
use ct_render::{Affine2, Layer, LayerContent, Scene};

pub(super) fn pixel_scale(canvas: [u32; 2], target: [u32; 2], fit: OutputFit) -> f32 {
    let sx = target[0] as f32 / canvas[0].max(1) as f32;
    let sy = target[1] as f32 / canvas[1].max(1) as f32;
    match fit {
        OutputFit::Contain => sx.min(sy),
        OutputFit::Cover | OutputFit::Stretch => sx.max(sy),
    }
}

pub fn fit_scene(scene: Scene, target: [u32; 2], fit: OutputFit) -> Scene {
    let same_aspect =
        scene.size[0] as u64 * target[1] as u64 == scene.size[1] as u64 * target[0] as u64;
    if fit == OutputFit::Stretch || same_aspect {
        return crate::composition::scale_scene(scene, target);
    }
    let sx = target[0] as f32 / scene.size[0].max(1) as f32;
    let sy = target[1] as f32 / scene.size[1].max(1) as f32;
    let scale = match fit {
        OutputFit::Contain => sx.min(sy),
        OutputFit::Cover => sx.max(sy),
        OutputFit::Stretch => unreachable!(),
    };
    let size = [scene.size[0] as f32 * scale, scene.size[1] as f32 * scale];
    // Extreme Cover aspect ratios must not allocate an unbounded render target.
    let raster_scale = (8192.0 / size[0].max(size[1]).max(1.0)).min(1.0);
    let raster = [
        (size[0] * raster_scale).round().max(1.0) as u32,
        (size[1] * raster_scale).round().max(1.0) as u32,
    ];
    let background = scene.background;
    let scene = crate::composition::scale_scene(scene, raster);
    Scene {
        size: target,
        background,
        layers: vec![Layer::new(
            LayerContent::Composition(Box::new(scene)),
            Affine2::rect([target[0] as f32 / 2.0, target[1] as f32 / 2.0], size, 0.0),
        )],
    }
}

/// A scaled group can be much larger than the visible output. Bound only its
/// intermediate raster; the outer transform retains its size, crop and perspective.
/// Each group caps its own raster, but nested groups are rescaled with their parent,
/// so the caps compound across levels: every renderer must apply this bound.
pub fn constrain_rasters(scene: &mut Scene, limit: u32) {
    constrain_layers(&mut scene.layers, limit.max(1));
}

/// Whether [`constrain_rasters`] would leave `scene` unchanged.
pub fn rasters_fit(scene: &Scene, limit: u32) -> bool {
    layers_fit(&scene.layers, limit.max(1))
}

fn layers_fit(layers: &[Layer], limit: u32) -> bool {
    layers.iter().all(|layer| {
        let content = match &layer.content {
            LayerContent::Composition(inner) => {
                inner.size[0].max(inner.size[1]) <= limit && rasters_fit(inner, limit)
            }
            _ => true,
        };
        content
            && layer.matte.as_ref().is_none_or(|matte| {
                layers_fit(&matte.layers, limit)
                    && matte
                        .backdrop
                        .as_ref()
                        .is_none_or(|backdrop| rasters_fit(backdrop, limit))
            })
    })
}

fn constrain_layers(layers: &mut [Layer], limit: u32) {
    for layer in layers {
        if let LayerContent::Composition(inner) = &mut layer.content {
            let largest = inner.size[0].max(inner.size[1]);
            if largest > limit {
                let factor = limit as f64 / largest as f64;
                let target = inner
                    .size
                    .map(|side| (side as f64 * factor).floor().max(1.0) as u32);
                **inner = crate::composition::scale_scene((**inner).clone(), target);
            }
            constrain_rasters(inner, limit);
        }
        if let Some(matte) = &mut layer.matte {
            constrain_layers(&mut matte.layers, limit);
            if let Some(backdrop) = &mut matte.backdrop {
                constrain_rasters(backdrop, limit);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ct_model::{Clip, ClipSource, Group, Project, Time};

    #[test]
    fn enlarged_group_rasters_fit_the_device_even_when_output_scaling_multiplies_them() {
        let mut project = Project::default();
        project.settings.canvas = [64, 64];
        let mut timeline = project.timeline.clone();
        timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(1.0),
                    ClipSource::Color([255; 4]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        let mut group = Clip::new(
            Time::ZERO,
            Time::from_seconds(1.0),
            ClipSource::Group(Box::new(Group {
                timeline,
                canvas: None,
            })),
            Time::ZERO,
            None,
        );
        group.transform.scale.value = 64.0;
        project.timeline.insert_clip(0, group).unwrap();
        let mut scene = fit_scene(
            crate::composition::build_scene(
                &project,
                Time::ZERO,
                16.0,
                &mut crate::scene_cache::SceneCache::new(),
                |_| None,
            ),
            [1024, 1024],
            OutputFit::Contain,
        );
        let transform = scene.layers[0].transform;
        let LayerContent::Composition(inner) = &scene.layers[0].content else {
            panic!("group");
        };
        assert!(
            inner.size[0] > 16384,
            "regression fixture must exceed a real GPU limit"
        );
        constrain_rasters(&mut scene, 1024);
        let LayerContent::Composition(inner) = &scene.layers[0].content else {
            panic!("group");
        };
        assert_eq!(inner.size, [1024, 1024]);
        assert_eq!(
            scene.layers[0].transform, transform,
            "raster cap must not change geometry"
        );
    }

    fn largest_raster(scene: &Scene) -> u32 {
        scene
            .layers
            .iter()
            .filter_map(|layer| match &layer.content {
                LayerContent::Composition(inner) => {
                    Some(inner.size[0].max(inner.size[1]).max(largest_raster(inner)))
                }
                _ => None,
            })
            .max()
            .unwrap_or(0)
    }

    #[test]
    fn nested_group_caps_compound_in_the_preview_path_until_constrained() {
        let group = |timeline, scale| {
            let mut clip = Clip::new(
                Time::ZERO,
                Time::from_seconds(1.0),
                ClipSource::Group(Box::new(Group {
                    timeline,
                    canvas: None,
                })),
                Time::ZERO,
                None,
            );
            clip.transform.scale.value = scale;
            clip
        };
        let mut project = Project::default();
        project.settings.canvas = [1920, 1080];
        let mut inner = project.timeline.clone();
        inner
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(1.0),
                    ClipSource::Color([255; 4]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        let mut middle = project.timeline.clone();
        middle.insert_clip(0, group(inner, 2.2)).unwrap();
        project.timeline.insert_clip(0, group(middle, 2.2)).unwrap();
        // The editor preview at full size (pixel scale 1, then the target scale).
        let scene = crate::composition::build_scene(
            &project,
            Time::ZERO,
            1.0,
            &mut crate::scene_cache::SceneCache::new(),
            |_| None,
        );
        let mut scene = crate::composition::scale_scene(scene, [1920, 1080]);
        let transforms = |scene: &Scene| {
            let LayerContent::Composition(outer) = &scene.layers[0].content else {
                panic!("outer group");
            };
            (scene.layers[0].transform, outer.layers[0].transform)
        };
        let before = transforms(&scene);
        assert!(
            largest_raster(&scene) > 8192,
            "fixture must exceed the preview device limit: {}",
            largest_raster(&scene)
        );
        assert!(!rasters_fit(&scene, 8192));
        constrain_rasters(&mut scene, 8192);
        assert!(largest_raster(&scene) <= 8192);
        assert!(rasters_fit(&scene, 8192));
        assert_eq!(transforms(&scene), before, "the cap keeps geometry");
    }
}
