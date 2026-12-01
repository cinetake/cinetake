//! The visual effects of a clip as the compositor's layer style.
//!
//! Model sizes are canvas pixels at the clip's scale 1, so they grow with the clip's
//! placement scale (which includes zoom transitions); [`crate::composition::scale_scene`]
//! takes them on to the output size. Rectangles of the picture (mask, crop) become
//! rectangles of the layer's unit square, through the crop and the media rotation.

use ct_model::effects::{MaskShape, VisualEffects};
use ct_model::{Clip, ClipSource, Time};
use ct_render::{
    BorderStyle, ChromaKeyStyle, ColorStyle, CustomColor, GlowStyle, LayerStyle, LutStyle,
    MaskStyle, ShadowStyle,
};

use crate::composition::Placement;
use crate::scene_cache::SceneCache;

/// Whether visual effects apply to clips of this kind: pictures and color areas, not
/// annotations (which have their own styles) or procedural backgrounds (drawn by their
/// own shader, which has no style path; they have their own colors).
pub fn has_visual_effects(source: &ClipSource) -> bool {
    source.has_video()
        && !matches!(
            source,
            ClipSource::Annotation(_) | ClipSource::Background(_)
        )
}

/// The unit-square rectangle `[u0, v0, u1, v1]` of the layer drawn for `pl` that shows
/// the part `[x0, y0, x1, y1]` of the clip's uncropped picture (fractions in display
/// orientation). It may reach beyond the unit square.
pub fn picture_rect(pl: &Placement, [x0, y0, x1, y1]: [f32; 4]) -> [f32; 4] {
    let unit = |x: f32, y: f32| {
        // Texture coordinates: the decoded picture is stored rotated (see `placement`).
        let (u, v) = crate::freeze_region::display_to_stored(pl.media_rotation, x, y);
        let [u0, v0, u1, v1] = pl.uv;
        [
            (u - u0) / (u1 - u0).max(1e-6),
            (v - v0) / (v1 - v0).max(1e-6),
        ]
    };
    let [a, b] = [unit(x0, y0), unit(x1, y1)];
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[0].max(b[0]),
        a[1].max(b[1]),
    ]
}

/// Straight RGBA in 0..=1.
fn rgba(c: [u8; 4]) -> [f32; 4] {
    c.map(|v| v as f32 / 255.0)
}

fn shadow(fx: &VisualEffects, k: f32) -> Option<ShadowStyle> {
    fx.shadow.map(|s| ShadowStyle {
        color: rgba(s.color),
        offset: s.offset.map(|v| v * k),
        blur: s.blur * k,
    })
}

fn glow(fx: &VisualEffects, k: f32) -> Option<GlowStyle> {
    fx.glow.map(|g| GlowStyle {
        color: rgba(g.color),
        radius: g.radius * k,
        intensity: g.intensity,
    })
}

/// The style of `clip` drawn at `pl`, or `None` when none of its effects changes the
/// layer. LUTs that cannot be loaded are left out. In a device frame the clip takes
/// the shape of the device's screen, and the device casts the clip's shadow and glow
/// (see [`device_style`]).
pub fn layer_style(clip: &Clip, pl: &Placement, cache: &mut SceneCache) -> Option<Box<LayerStyle>> {
    layer_style_at(clip, pl, cache, clip.start)
}

pub(crate) fn layer_style_at(
    clip: &Clip,
    pl: &Placement,
    cache: &mut SceneCache,
    time: Time,
) -> Option<Box<LayerStyle>> {
    if !has_visual_effects(&clip.source) {
        return None;
    }
    let fx = &clip.effects;
    let k = pl.scale;
    let frame = crate::device_frames::drawn_frame(clip);
    // The clip's own crop: its edge gets the corners and the border, not a wipe's.
    let [l, t, r, b] = pl.own_crop;
    let style = LayerStyle {
        chroma_key: fx.chroma_key.map(|key| ChromaKeyStyle {
            color: key.color.map(|v| v as f32 / 255.0),
            tolerance: key.tolerance,
            softness: key.softness,
            despill: key.despill,
        }),
        color: fx.color.map(|c| ColorStyle {
            brightness: c.brightness,
            contrast: c.contrast,
            saturation: c.saturation,
            temperature: c.temperature,
            gamma: c.gamma,
        }),
        lut: fx.lut.as_ref().and_then(|lut| {
            Some(LutStyle {
                lut: cache.lut(&lut.path)?,
                strength: lut.strength,
            })
        }),
        custom_color: fx
            .custom_color
            .as_ref()
            .filter(|effect| effect.enabled)
            .map(|effect| {
                let offset = i128::from(time.0) - i128::from(clip.start.0);
                let duration = i128::from(clip.duration.0.max(1));
                CustomColor {
                    expression: effect.package.expression.clone(),
                    parameters: effect.shader_parameters(),
                    progress: (offset.clamp(0, duration) as f64 / duration as f64) as f32,
                    cursor: effect.package.uses_recorded_cursor().then(Default::default),
                }
            }),
        shape: picture_rect(pl, [l, t, 1.0 - r, 1.0 - b]),
        corner_radius: match frame {
            Some(frame) => crate::device_frames::screen_radius(clip, frame, pl),
            None => fx.corners.map_or(0.0, |c| c.radius.max(0.0) * k),
        },
        mask: fx.mask.map(|m| {
            let [left, top, width, height] = m.rect;
            MaskStyle {
                ellipse: m.shape == MaskShape::Ellipse,
                rect: picture_rect(pl, [left, top, left + width, top + height]),
                radius: m.radius * k,
                feather: m.feather * k,
                invert: m.invert,
            }
        }),
        border: fx.border.map(|border| BorderStyle {
            color: rgba(border.color),
            width: border.width * k,
        }),
        shadow: shadow(fx, k).filter(|_| frame.is_none()),
        glow: glow(fx, k).filter(|_| frame.is_none()),
        // The spotlight follows the recorded cursor (see `composition::cursor_layers`).
        ..LayerStyle::default()
    };
    let changes = style.chroma_key.is_some()
        || style.color.is_some()
        || style.lut.is_some()
        || style.custom_color.is_some()
        || style.corner_radius > 0.0
        || style.mask.is_some()
        || style.border.is_some()
        || style.shadow.is_some()
        || style.glow.is_some();
    changes.then(|| Box::new(style))
}

/// The shadow and glow of a clip in a device frame as the style of the device's
/// silhouette (its screen filled) drawn under the clip: only they are drawn, so that
/// they follow the whole device. The caller leaves the screen out of them. `None`
/// when neither would show.
pub fn device_style(clip: &Clip, pl: &Placement) -> Option<Box<LayerStyle>> {
    let fx = &clip.effects;
    let style = LayerStyle {
        shadow: shadow(fx, pl.scale).filter(|s| s.color[3] > 0.0),
        glow: glow(fx, pl.scale).filter(|g| g.color[3] > 0.0 && g.intensity > 0.0),
        underlay_only: true,
        ..LayerStyle::default()
    };
    (style.shadow.is_some() || style.glow.is_some()).then(|| Box::new(style))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composition::{build_scene, placement, scale_scene};
    use ct_model::effects::{
        Border, COLOR_PRESETS, DeviceFrame, DropShadow, Glow, LutFilter, Mask, RoundedCorners,
    };
    use ct_model::timeline::Edge;
    use ct_model::transition::{Direction, Transition, TransitionKind};
    use ct_model::{
        Annotation, ClipId, MediaId, MediaInfo, MediaItem, Project, Time, VideoStreamInfo,
    };
    use ct_render::{ImageData, Layer, LayerContent};

    fn close(a: [f32; 4], b: [f32; 4]) -> bool {
        (0..4).all(|i| (a[i] - b[i]).abs() < 1e-4)
    }

    fn clip_mut(p: &mut Project, id: ClipId) -> &mut Clip {
        let r = p.timeline.find(id).unwrap();
        &mut p.timeline.tracks[r.track].clips[r.index]
    }

    fn color_project() -> (Project, ClipId) {
        let mut p = Project::default();
        let clip = Clip::new(
            Time::ZERO,
            Time::from_seconds(5.0),
            ClipSource::Color([200, 40, 40, 255]),
            Time::ZERO,
            None,
        );
        let id = p.timeline.insert_clip(0, clip).unwrap();
        (p, id)
    }

    /// A 1920×1080 video stored with `rotation`, from 0 to 5 s.
    fn video_project(rotation: i32) -> (Project, ClipId) {
        let mut p = Project::default();
        p.media.push(MediaItem {
            id: MediaId(1),
            path: "v.mp4".into(),
            name: "v.mp4".into(),
            info: MediaInfo {
                duration: Time::from_seconds(10.0),
                container: "mp4".into(),
                video: vec![VideoStreamInfo {
                    index: 0,
                    width: 1920,
                    height: 1080,
                    frame_rate: None,
                    codec: "h264".into(),
                    pixel_format: "yuv420p".into(),
                    rotation,
                    bit_rate: None,
                    title: None,
                }],
                audio: vec![],
                file_size: 0,
                is_still_image: false,
            },
            cursor: None,
            provenance: None,
        });
        let clip = Clip::new(
            Time::ZERO,
            Time::from_seconds(5.0),
            ClipSource::Media {
                media: MediaId(1),
                video_stream: Some(0),
                audio_stream: None,
            },
            Time::ZERO,
            Some(Time::from_seconds(10.0)),
        );
        let id = p.timeline.insert_clip(0, clip).unwrap();
        (p, id)
    }

    fn any_frame(key: ClipId) -> Option<ImageData> {
        Some(ImageData {
            key: key.0,
            serial: 1,
            width: 1,
            height: 1,
            rgba: std::sync::Arc::new(vec![0; 4]),
        })
    }

    fn first_layer(p: &Project, t: Time) -> Layer {
        build_scene(p, t, 1.0, &mut SceneCache::new(), any_frame).layers[0].clone()
    }

    #[test]
    fn sizes_grow_with_the_clip_and_the_output() {
        let (mut p, id) = color_project();
        {
            let clip = clip_mut(&mut p, id);
            clip.transform.scale.value = 0.5;
            clip.effects.corners = Some(RoundedCorners { radius: 24.0 });
            clip.effects.border = Some(Border {
                color: [255, 0, 0, 255],
                width: 8.0,
            });
            clip.effects.shadow = Some(DropShadow {
                color: [0, 0, 0, 128],
                offset: [10.0, 14.0],
                blur: 28.0,
            });
            clip.effects.glow = Some(Glow::default());
            clip.effects.mask = Some(Mask {
                radius: 6.0,
                feather: 4.0,
                ..Mask::default()
            });
        }
        let scene = build_scene(&p, Time::ZERO, 1.0, &mut SceneCache::new(), any_frame);
        let style = scene.layers[0].style.as_deref().unwrap();
        assert_eq!(style.corner_radius, 12.0);
        let border = style.border.unwrap();
        assert_eq!((border.width, border.color), (4.0, [1.0, 0.0, 0.0, 1.0]));
        let shadow = style.shadow.unwrap();
        assert_eq!((shadow.offset, shadow.blur), ([5.0, 7.0], 14.0));
        assert!((shadow.color[3] - 128.0 / 255.0).abs() < 1e-6);
        assert_eq!(style.glow.unwrap().radius, 16.0);
        let mask = style.mask.unwrap();
        assert_eq!((mask.radius, mask.feather), (3.0, 2.0));
        assert!(close(mask.rect, [0.1, 0.1, 0.9, 0.9]), "{:?}", mask.rect);

        // An output of half the canvas width and a quarter of its height.
        let scaled = scale_scene(scene, [960, 270]);
        let style = scaled.layers[0].style.as_deref().unwrap();
        let s = (0.5 + 0.25) / 2.0;
        assert_eq!(style.corner_radius, 12.0 * s);
        assert_eq!(style.shadow.unwrap().offset, [2.5, 1.75]);
        assert_eq!(style.shadow.unwrap().blur, 14.0 * s);
        assert_eq!(style.border.unwrap().width, 4.0 * s);
        assert_eq!(style.mask.unwrap().feather, 2.0 * s);
        assert!(close(style.mask.unwrap().rect, mask.rect), "unit square");
    }

    #[test]
    fn masks_follow_the_crop() {
        let (mut p, id) = video_project(0);
        {
            let clip = clip_mut(&mut p, id);
            clip.transform.crop = ct_model::Animatable::constant([0.5, 0.0, 0.0, 0.0]);
            clip.effects.mask = Some(Mask {
                rect: [0.5, 0.25, 0.25, 0.5],
                ..Mask::default()
            });
        }
        let layer = first_layer(&p, Time::ZERO);
        assert_eq!(layer.uv, [0.5, 0.0, 1.0, 1.0]);
        let style = layer.style.unwrap();
        // The right half is drawn: the mask covers its left half.
        assert!(close(style.mask.unwrap().rect, [0.0, 0.25, 0.5, 0.75]));
        assert!(close(style.shape, [0.0, 0.0, 1.0, 1.0]));
    }

    #[test]
    fn masks_follow_the_media_rotation() {
        let mask = Mask {
            // The top left of the upright picture: x 0..0.5, y 0..0.25.
            rect: [0.0, 0.0, 0.5, 0.25],
            ..Mask::default()
        };
        let mapped = |rotation: i32| {
            let (mut p, id) = video_project(rotation);
            clip_mut(&mut p, id).effects.mask = Some(mask);
            let clip = p.timeline.clip(id).unwrap();
            let pl = placement(&p, clip, 0, Time::ZERO).unwrap();
            let style = layer_style(clip, &pl, &mut SceneCache::new()).unwrap();
            (pl, style.mask.unwrap().rect)
        };
        // The decoded picture is stored turned, and with it the layer's unit square.
        assert!(close(mapped(0).1, [0.0, 0.0, 0.5, 0.25]));
        assert!(
            close(mapped(90).1, [0.0, 0.5, 0.25, 1.0]),
            "{:?}",
            mapped(90).1
        );
        assert!(close(mapped(180).1, [0.5, 0.75, 1.0, 1.0]));
        assert!(close(mapped(270).1, [0.75, 0.0, 1.0, 0.5]));
        // On the canvas the mask's centre lies at the same place of the upright
        // picture every time.
        for rotation in [0, 90, 180, 270] {
            let (pl, r) = mapped(rotation);
            let drawn = pl.transform.apply((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0);
            let upright = pl.full_transform.apply(0.25, 0.125);
            assert!(
                (drawn[0] - upright[0]).abs() < 0.5 && (drawn[1] - upright[1]).abs() < 0.5,
                "rotation {rotation}: {drawn:?} instead of {upright:?}"
            );
        }
    }

    #[test]
    fn wipes_cut_the_layer_but_not_its_shape() {
        let (mut p, id) = color_project();
        clip_mut(&mut p, id).effects.corners = Some(RoundedCorners::default());
        p.timeline
            .set_transition(
                id,
                Edge::Start,
                Some(Transition {
                    easing: None,
                    kind: TransitionKind::Wipe(Direction::Right),
                    duration: Time::from_seconds(1.0),
                }),
            )
            .unwrap();
        let layer = first_layer(&p, Time::from_millis(500));
        let [u0, _, u1, _] = layer.uv;
        assert!(u1 - u0 < 0.9, "partly wiped: {:?}", layer.uv);
        let shape = layer.style.unwrap().shape;
        // The whole picture, of which the layer shows a part.
        let width = (shape[2] - shape[0]) * (u1 - u0);
        assert!((width - 1.0).abs() < 1e-4, "{shape:?}");
    }

    #[test]
    fn only_drawn_effects_of_picture_clips_make_a_style() {
        let (mut p, id) = color_project();
        assert!(first_layer(&p, Time::ZERO).style.is_none(), "no effects");
        clip_mut(&mut p, id).effects.device_frame = Some(DeviceFrame::default());
        assert!(
            first_layer(&p, Time::ZERO).style.is_none(),
            "frames are drawn elsewhere"
        );
        clip_mut(&mut p, id).effects.shadow = Some(DropShadow::default());
        let scene = build_scene(&p, Time::ZERO, 1.0, &mut SceneCache::new(), any_frame);
        let [device, clip, _] = &scene.layers[..] else {
            panic!("device, clip and device: {:#?}", scene.layers);
        };
        assert!(
            device.style.as_ref().unwrap().shadow.is_some(),
            "cast by the device"
        );
        assert!(clip.style.is_none(), "not by the screen on its own");
        clip_mut(&mut p, id).effects.device_frame = None;
        assert!(first_layer(&p, Time::ZERO).style.is_some());

        let mut text = Clip::new(
            Time::ZERO,
            Time::from_seconds(5.0),
            ClipSource::Annotation(Box::new(Annotation::text("Hello"))),
            Time::ZERO,
            None,
        );
        text.effects.shadow = Some(DropShadow::default());
        let mut p = Project::default();
        p.timeline.insert_clip(0, text).unwrap();
        let scene = build_scene(&p, Time::ZERO, 1.0, &mut SceneCache::new(), any_frame);
        assert!(!scene.layers.is_empty());
        assert!(scene.layers.iter().all(|l| l.style.is_none()));
    }

    #[test]
    fn device_frames_shape_the_clip_and_cast_its_shadow() {
        use ct_model::effects::DeviceKind;
        let (mut p, id) = color_project();
        {
            let clip = clip_mut(&mut p, id);
            clip.transform.scale.value = 0.5;
            clip.transform.opacity.value = 0.64;
            clip.effects.corners = Some(RoundedCorners { radius: 10.0 });
            clip.effects.border = Some(Border::default());
            clip.effects.shadow = Some(DropShadow::default());
            clip.effects.glow = Some(Glow::default());
            clip.effects.device_frame = Some(DeviceFrame {
                kind: DeviceKind::Phone,
                light: false,
            });
        }
        let scene = build_scene(&p, Time::ZERO, 1.0, &mut SceneCache::new(), any_frame);
        let [under, clip, over] = &scene.layers[..] else {
            panic!("device, clip and device: {:#?}", scene.layers);
        };
        // The clip keeps its border and takes the phone screen's corners (7 % of its
        // shorter side, 540 px here, beat the 10 × 0.5 px of its own). The device's
        // silhouette under it casts the shadow and glow, sized as the clip's would be,
        // and leaves the screen out; the clip casts none of its own.
        let style = clip.style.as_deref().unwrap();
        assert!((style.corner_radius - 0.07 * 540.0).abs() < 1e-3);
        assert!(style.border.is_some());
        assert!(style.shadow.is_none() && style.glow.is_none());
        let device = under.style.as_deref().unwrap();
        let (shadow, glow) = (device.shadow.unwrap(), device.glow.unwrap());
        assert_eq!((shadow.offset, shadow.blur), ([5.0, 7.0], 14.0));
        assert_eq!(shadow.color[3], 150.0 / 255.0);
        assert_eq!((glow.radius, glow.color[3]), (16.0, 1.0));
        assert!(device.underlay_only, "the silhouette itself is not drawn");
        assert!(device.border.is_none() && device.corner_radius == 0.0);
        assert!(over.style.is_none());
        assert_eq!(under.transform, over.transform);
        let LayerContent::PremultipliedImage(frame) = &over.content else {
            panic!("frame image: {over:?}");
        };
        let LayerContent::PremultipliedImage(silhouette) = &under.content else {
            panic!("silhouette image: {under:?}");
        };
        assert_ne!(frame.key, silhouette.key);
        assert_eq!(
            (frame.width, frame.height),
            (silhouette.width, silhouette.height)
        );
        // The screen, where the clip lies: the clip's corners at the opening's corners.
        let [u0, v0, u1, v1] = device.knockout.unwrap();
        for (corner, [u, v]) in
            clip.transform
                .corners()
                .into_iter()
                .zip([[u0, v0], [u1, v0], [u1, v1], [u0, v1]])
        {
            let at = under.transform.apply(u, v);
            assert!(
                (at[0] - corner[0]).abs() < 1e-2 && (at[1] - corner[1]).abs() < 1e-2,
                "{at:?} vs {corner:?}"
            );
        }
        // Below full opacity the four fade as one picture.
        let group = ct_render::LayerGroup {
            id: id.0,
            opacity: 0.64,
        };
        for layer in [under, clip, over] {
            assert_eq!(layer.group, Some(group));
            assert_eq!(layer.opacity, 1.0);
        }

        // Larger rounded corners round the screen as well.
        clip_mut(&mut p, id).effects.corners = Some(RoundedCorners { radius: 100.0 });
        let scene = build_scene(&p, Time::ZERO, 1.0, &mut SceneCache::new(), any_frame);
        let style = scene.layers[1].style.as_deref().unwrap();
        assert_eq!(style.corner_radius, 50.0);
    }

    #[test]
    fn unusable_luts_are_left_out() {
        let (mut p, id) = color_project();
        clip_mut(&mut p, id).effects.lut = Some(LutFilter {
            path: std::env::temp_dir().join("ct-missing-look.cube"),
            strength: 1.0,
        });
        assert!(first_layer(&p, Time::ZERO).style.is_none());
        clip_mut(&mut p, id).effects.color = Some(COLOR_PRESETS[0].1);
        let style = first_layer(&p, Time::ZERO).style.unwrap();
        assert!(style.lut.is_none() && style.color.is_some());
    }
}
