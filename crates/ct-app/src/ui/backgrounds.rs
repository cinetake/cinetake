//! Procedural backgrounds: the gallery in the Media drawer (click a tile to add the
//! background behind everything at the playhead) and the properties of background
//! clips.

use crate::ui::direction::GridExt as _;
use crate::ui::widgets::ComboBoxExt as _;
use std::collections::HashMap;

use ct_i18n::tr;
use ct_model::{Background, BackgroundKind, Clip, ClipId, ClipSource, EditError, Time};
use ct_render::{Affine2, Compositor, GpuContext, Layer, LayerContent, RenderTarget, Scene};
use egui::{
    Color32, ColorImage, ComboBox, Grid, Rect, Response, RichText, Sense, Slider, StrokeKind,
    TextureHandle, TextureOptions, Ui, vec2,
};
use egui_phosphor::regular as icon;

use crate::app::EditorApp;
use crate::theme::{Palette, brand};

/// Length of a background added from the gallery.
const DURATION: Time = Time::from_millis(5_000);
/// Clip time the gallery previews show.
const PREVIEW_TIME: f64 = 2.0;

/// Drawer state: rendered tile previews and the compositor that renders them.
#[derive(Default)]
pub struct BackgroundsState {
    thumbnails: HashMap<(BackgroundKind, u32, u32), TextureHandle>,
    compositor: Option<Compositor>,
    /// A thumbnail could not be read back (for example after a device loss). The
    /// tiles keep their painted previews for the rest of the session instead of
    /// rendering, waiting for and logging every tile on every repaint.
    gpu_failed: bool,
}

/// Message id of a background kind's name.
pub fn kind_label(kind: BackgroundKind) -> &'static str {
    match kind {
        BackgroundKind::Gradient => "background-gradient",
        BackgroundKind::Radial => "background-radial",
        BackgroundKind::Flow => "background-flow",
        BackgroundKind::Waves => "background-waves",
        BackgroundKind::Stripes => "background-stripes",
        BackgroundKind::Bokeh => "background-bokeh",
    }
}

/// Short label for a background clip.
pub fn label(background: &Background) -> String {
    tr(kind_label(background.kind))
}

/// The gallery's background of `kind`: each kind comes with colors that suit it.
pub fn preset(kind: BackgroundKind) -> Background {
    let colors = match kind {
        BackgroundKind::Gradient => Background::default().colors,
        BackgroundKind::Radial => [[250, 214, 160, 255], [226, 112, 92, 255], [72, 34, 72, 255]],
        BackgroundKind::Flow => [[18, 36, 84, 255], [36, 132, 164, 255], [146, 222, 204, 255]],
        BackgroundKind::Waves => [[22, 28, 58, 255], [74, 62, 150, 255], [236, 138, 156, 255]],
        BackgroundKind::Stripes => [[34, 35, 42, 255], [44, 46, 55, 255], [56, 58, 70, 255]],
        BackgroundKind::Bokeh => [[10, 18, 40, 255], [44, 32, 86, 255], [248, 186, 116, 255]],
    };
    Background {
        colors,
        ..Background::new(kind)
    }
}

/// Collapsible gallery of backgrounds, for the Media drawer.
pub fn gallery(ui: &mut Ui, app: &mut EditorApp, palette: &Palette) {
    egui::CollapsingHeader::new(RichText::new(tr("backgrounds-title")).strong())
        .id_salt("backgrounds_gallery")
        .default_open(true)
        .show(ui, |ui| {
            ui.label(
                RichText::new(tr("backgrounds-hint"))
                    .small()
                    .color(palette.text_weak),
            );
            ui.add_space(4.0);
            let gap = 6.0;
            let width = ((ui.available_width() - 2.0 * gap) / 3.0).floor().max(40.0);
            let size = vec2(width, (width * 9.0 / 16.0).round());
            for row in BackgroundKind::ALL.chunks(3) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for kind in row {
                        if tile(ui, app, *kind, size, palette).clicked() {
                            let at = app.state.playhead;
                            add_background(app, preset(*kind), at);
                        }
                    }
                });
                ui.add_space(gap);
            }
        });
    ui.add_space(6.0);
}

fn tile(
    ui: &mut Ui,
    app: &mut EditorApp,
    kind: BackgroundKind,
    size: egui::Vec2,
    palette: &Palette,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let name = tr(kind_label(kind));
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &name));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    match thumbnail(ui, app, kind, rect.size()) {
        Some(texture) => {
            egui::Image::from_texture(egui::load::SizedTexture::from_handle(&texture))
                .corner_radius(6)
                .paint_at(ui, rect);
        }
        None => painted_preview(ui.painter(), rect, &preset(kind)),
    }
    let painter = ui.painter_at(rect);
    let galley = painter.layout_no_wrap(name, egui::FontId::proportional(11.0), Color32::WHITE);
    let badge = Rect::from_min_size(
        rect.left_bottom() + vec2(4.0, -galley.size().y - 6.0),
        galley.size() + vec2(8.0, 2.0),
    );
    painter.rect_filled(badge, 4, Color32::from_black_alpha(150));
    painter.galley(badge.min + vec2(4.0, 1.0), galley, Color32::WHITE);
    let stroke = if response.hovered() {
        egui::Stroke::new(1.5, brand::ACCENT_HOVER)
    } else {
        egui::Stroke::new(1.0, palette.border)
    };
    painter.rect_stroke(rect, 6, stroke, StrokeKind::Inside);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The preset of `kind` rendered by the compositor at about the tile's pixel size
/// (cached). The size goes in steps of 16 pixels, so resizing the drawer renders
/// (and waits for the GPU) only now and then.
fn thumbnail(
    ui: &Ui,
    app: &mut EditorApp,
    kind: BackgroundKind,
    size: egui::Vec2,
) -> Option<TextureHandle> {
    let ppp = ui.ctx().pixels_per_point();
    let w = ((size.x * ppp / 16.0).ceil().max(1.0) * 16.0) as u32;
    let h = ((w as f32 * size.y / size.x.max(1.0)).round().max(1.0)) as u32;
    let state = &mut app.state.backgrounds;
    if let Some(texture) = state.thumbnails.get(&(kind, w, h)) {
        return Some(texture.clone());
    }
    let gpu = app.canvas_renderer.as_ref()?.gpu_context();
    let rgba = render_thumbnail(state, &gpu, kind, [w, h])?;
    let image = ColorImage::from_rgba_premultiplied([w as usize, h as usize], &rgba);
    let texture = ui
        .ctx()
        .load_texture("background-thumbnail", image, TextureOptions::LINEAR);
    if state.thumbnails.len() > 64 {
        state.thumbnails.clear();
    }
    state.thumbnails.insert((kind, w, h), texture.clone());
    Some(texture)
}

/// The preset of `kind` rendered at `size` as premultiplied RGBA. A lost device
/// must not take the editor down: the first failed readback is remembered, and
/// from then on the tiles fall back to the painted gradient without touching the
/// GPU again.
fn render_thumbnail(
    state: &mut BackgroundsState,
    gpu: &GpuContext,
    kind: BackgroundKind,
    [w, h]: [u32; 2],
) -> Option<Vec<u8>> {
    if state.gpu_failed {
        return None;
    }
    let compositor = state
        .compositor
        .get_or_insert_with(|| Compositor::new(&gpu.device, &gpu.queue));
    let content =
        ct_engine::backgrounds::procedural(&preset(kind), Time::from_seconds(PREVIEW_TIME));
    let [fw, fh] = [w as f32, h as f32];
    let scene = Scene {
        size: [w, h],
        background: [0.0, 0.0, 0.0, 1.0],
        layers: vec![Layer::new(
            LayerContent::Procedural(content),
            Affine2::rect([fw / 2.0, fh / 2.0], [fw, fh], 0.0),
        )],
    };
    let target = RenderTarget::new(&gpu.device, [w, h]);
    compositor.render(&scene, &target);
    match target.try_read_rgba(&gpu.device, &gpu.queue) {
        Ok(rgba) => Some(rgba),
        Err(error) => {
            log::warn!("background thumbnails fall back to painted previews: {error}");
            state.gpu_failed = true;
            state.compositor = None;
            None
        }
    }
}

/// Without a GPU: the three colors as a horizontal gradient.
fn painted_preview(painter: &egui::Painter, rect: Rect, background: &Background) {
    let [a, b, c] = background
        .colors
        .map(|[r, g, b, _]| Color32::from_rgb(r, g, b));
    let mut mesh = egui::Mesh::default();
    let xs = [rect.left(), rect.center().x, rect.right()];
    for (x, color) in xs.into_iter().zip([a, b, c]) {
        mesh.colored_vertex(egui::pos2(x, rect.top()), color);
        mesh.colored_vertex(egui::pos2(x, rect.bottom()), color);
    }
    for i in [0u32, 2] {
        mesh.add_triangle(i, i + 1, i + 2);
        mesh.add_triangle(i + 1, i + 3, i + 2);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Adds a background clip at `start` behind everything: on the bottom track when it
/// is free there, otherwise on a new bottom track. One undo step.
pub fn add_background(app: &mut EditorApp, background: Background, start: Time) -> Option<ClipId> {
    let start = start.clamp_min(Time::ZERO);
    let clip = Clip::new(
        start,
        DURATION,
        ClipSource::Background(background),
        Time::ZERO,
        None,
    );
    let end = start + DURATION;
    let was_empty = app.timeline_end() == Time::ZERO;
    app.finish_live_edit();
    let id = app.edit("Add background", |p| {
        let timeline = &mut p.timeline;
        let bottom_free = timeline
            .tracks
            .first()
            .is_some_and(|t| !t.locked && t.is_free(start, end, &[]));
        if !bottom_free {
            timeline.add_track(0);
        }
        match timeline.insert_clip(0, clip.clone()) {
            // A magnetic bottom track may still have no room.
            Err(EditError::Overlap | EditError::Locked) => {
                timeline.add_track(0);
                timeline.insert_clip(0, clip)
            }
            other => other,
        }
    })?;
    app.set_selection(vec![id]);
    app.settings.show_properties = true;
    if was_empty {
        app.state.timeline.request_fit();
    }
    Some(id)
}

/// Applies `f` to the background of clip `id` (`live`: part of a drag or color pick).
fn change(app: &mut EditorApp, id: ClipId, live: bool, f: impl FnOnce(&mut Background)) {
    let apply = |c: &mut Clip| {
        if let ClipSource::Background(bg) = &mut c.source {
            f(bg);
        }
    };
    if live {
        app.edit_clip_live("Edit background", id, apply);
    } else {
        app.finish_live_edit();
        app.edit("Edit background", |p| {
            let r = p.timeline.find(id).ok_or(EditError::NotFound)?;
            apply(&mut p.timeline.tracks[r.track].clips[r.index]);
            Ok(())
        });
    }
}

fn weak(ui: &mut Ui, label: &str, palette: &Palette) {
    ui.label(RichText::new(tr(label)).color(palette.text_weak));
}

/// Properties of a background clip: pattern, colors, speed, size and direction.
pub fn properties(
    ui: &mut Ui,
    app: &mut EditorApp,
    id: ClipId,
    background: &Background,
    palette: &Palette,
) {
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(icon::GRADIENT).color(brand::ACCENT_HOVER));
        ui.label(RichText::new(tr("prop-background")).strong());
    });
    ui.separator();
    let bg = *background;
    Grid::new(("background_props", id))
        .num_columns(2)
        .spacing([8.0, 6.0])
        .show_in_direction(ui, |ui| {
            crate::ui::direction::cells(
                ui,
                |ui| {
                    weak(ui, "prop-pattern", palette);
                },
                |ui| {
                    let mut picked = None;
                    ComboBox::from_id_salt(("background_kind", id))
                        .selected_text(tr(kind_label(bg.kind)))
                        .show_choices(ui, |ui| {
                            for kind in BackgroundKind::ALL {
                                if ui
                                    .selectable_label(kind == bg.kind, tr(kind_label(kind)))
                                    .clicked()
                                {
                                    picked = Some(kind);
                                }
                            }
                        });
                    if let Some(kind) = picked
                        && kind != bg.kind
                    {
                        change(app, id, false, |b| b.kind = kind);
                    }
                },
            );

            weak(ui, "prop-colors", palette);
            ui.horizontal(|ui| {
                for i in 0..3 {
                    let mut color = bg.colors[i];
                    if crate::ui::widgets::color_button(ui, &mut color, &tr("prop-colors"))
                        .changed()
                    {
                        change(app, id, true, |b| b.colors[i] = color);
                    }
                }
            });
            ui.end_row();

            crate::ui::direction::cells(
                ui,
                |ui| {
                    weak(ui, "prop-speed", palette);
                },
                |ui| {
                    let mut speed = bg.speed;
                    if ui
                        .add(
                            Slider::new(&mut speed, 0.0..=3.0)
                                .suffix("×")
                                .max_decimals(2),
                        )
                        .changed()
                    {
                        change(app, id, true, |b| b.speed = speed);
                    }
                },
            );

            weak(ui, "prop-pattern-size", palette);
            let mut scale = bg.scale * 100.0;
            if ui
                .add(
                    Slider::new(&mut scale, 25.0..=400.0)
                        .suffix(" %")
                        .logarithmic(true)
                        .max_decimals(0),
                )
                .changed()
            {
                change(app, id, true, |b| b.scale = scale / 100.0);
            }
            ui.end_row();

            // Radial, flow and bokeh patterns have no direction.
            if matches!(
                bg.kind,
                BackgroundKind::Gradient | BackgroundKind::Waves | BackgroundKind::Stripes
            ) {
                crate::ui::direction::cells(
                    ui,
                    |ui| {
                        weak(ui, "prop-angle", palette);
                    },
                    |ui| {
                        let mut angle = bg.angle.rem_euclid(360.0);
                        if ui
                            .add(
                                Slider::new(&mut angle, 0.0..=360.0)
                                    .suffix("°")
                                    .max_decimals(0),
                            )
                            .changed()
                        {
                            change(app, id, true, |b| b.angle = angle);
                        }
                    },
                );
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_thumbnail_readback_is_remembered_instead_of_retried() {
        let gpu = ct_render::headless_device().expect("GPU or software adapter for thumbnails");
        let mut state = BackgroundsState::default();
        let rgba = render_thumbnail(&mut state, &gpu, BackgroundKind::Gradient, [16, 9])
            .expect("thumbnail on a working device");
        assert_eq!(rgba.len(), 16 * 9 * 4);
        assert!(state.compositor.is_some());
        gpu.device.destroy();
        assert!(render_thumbnail(&mut state, &gpu, BackgroundKind::Waves, [16, 9]).is_none());
        assert!(state.gpu_failed);
        assert!(state.compositor.is_none(), "the lost compositor is dropped");
        // Other tiles and later repaints fall back to the painted preview without
        // rendering or waiting for a readback again.
        for _ in 0..3 {
            for kind in BackgroundKind::ALL {
                assert!(render_thumbnail(&mut state, &gpu, kind, [32, 18]).is_none());
            }
        }
        assert!(state.compositor.is_none(), "no new compositor was created");
    }
}
