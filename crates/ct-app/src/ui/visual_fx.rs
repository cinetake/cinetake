//! Visual effects drawer: effects and color looks for the selected video, image and
//! color clips (a freeze region for video files only), applied by a click or by
//! dragging them onto a clip in the timeline.

use std::path::PathBuf;

use ct_engine::layer_style::has_visual_effects;
use ct_engine::lut::LutError;
use ct_i18n::tr;
use ct_model::effects::{
    BackgroundRemoval, Border, COLOR_PRESETS, ChromaKey, ColorAdjust, DeviceFrame, DropShadow,
    FreezeRegion, Glow, LutFilter, Mask, MotionBlur, RoundedCorners, VisualEffects,
};
use ct_model::{Clip, ClipId, EditError, Time};
use egui::text::LayoutJob;
use egui::{
    Align2, Color32, FontId, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, WidgetInfo,
    WidgetType, vec2,
};
use egui_phosphor::regular as icon;

use crate::app::EditorApp;
use crate::theme::{Palette, brand};
pub mod commands;

/// The effects of a clip, in the order the renderer applies them, except the freeze
/// region: it patches the decoded picture before all others and is listed next to the
/// other area effect, the mask.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FxKind {
    ChromaKey,
    BackgroundRemoval,
    Color,
    Lut,
    Mask,
    FreezeRegion,
    Corners,
    Border,
    Shadow,
    Glow,
    DeviceFrame,
    MotionBlur,
}

impl FxKind {
    pub const ALL: [FxKind; 12] = [
        FxKind::ChromaKey,
        FxKind::BackgroundRemoval,
        FxKind::Color,
        FxKind::Lut,
        FxKind::Mask,
        FxKind::FreezeRegion,
        FxKind::Corners,
        FxKind::Border,
        FxKind::Shadow,
        FxKind::Glow,
        FxKind::DeviceFrame,
        FxKind::MotionBlur,
    ];

    pub fn icon(self) -> &'static str {
        match self {
            FxKind::ChromaKey => icon::DROP_SLASH,
            FxKind::BackgroundRemoval => icon::USER_FOCUS,
            FxKind::Color => icon::CIRCLE_HALF_TILT,
            FxKind::Lut => icon::SWATCHES,
            FxKind::Mask => icon::SELECTION,
            FxKind::FreezeRegion => icon::SNOWFLAKE,
            FxKind::Corners => icon::SQUARE,
            FxKind::Border => icon::RECTANGLE,
            FxKind::Shadow => icon::SUBTRACT_SQUARE,
            FxKind::Glow => icon::SUN,
            FxKind::DeviceFrame => icon::LAPTOP,
            FxKind::MotionBlur => icon::WIND,
        }
    }

    /// Message id of the name.
    pub fn label(self) -> &'static str {
        match self {
            FxKind::ChromaKey => "visual-fx-chroma-key",
            FxKind::BackgroundRemoval => "visual-fx-background-removal",
            FxKind::Color => "visual-fx-color",
            FxKind::Lut => "visual-fx-lut",
            FxKind::Mask => "visual-fx-mask",
            FxKind::FreezeRegion => "visual-fx-freeze",
            FxKind::Corners => "visual-fx-corners",
            FxKind::Border => "visual-fx-border",
            FxKind::Shadow => "visual-fx-shadow",
            FxKind::Glow => "visual-fx-glow",
            FxKind::DeviceFrame => "visual-fx-device-frame",
            FxKind::MotionBlur => "visual-fx-motion-blur",
        }
    }

    /// Message id of the one-line description.
    fn hint(self) -> &'static str {
        match self {
            FxKind::ChromaKey => "visual-fx-chroma-key-hint",
            FxKind::BackgroundRemoval => "visual-fx-background-removal-hint",
            FxKind::Color => "visual-fx-color-hint",
            FxKind::Lut => "visual-fx-lut-hint",
            FxKind::Mask => "visual-fx-mask-hint",
            FxKind::FreezeRegion => "visual-fx-freeze-hint",
            FxKind::Corners => "visual-fx-corners-hint",
            FxKind::Border => "visual-fx-border-hint",
            FxKind::Shadow => "visual-fx-shadow-hint",
            FxKind::Glow => "visual-fx-glow-hint",
            FxKind::DeviceFrame => "visual-fx-device-frame-hint",
            FxKind::MotionBlur => "visual-fx-motion-blur-hint",
        }
    }

    /// Whether the effect can be put on `clip`: a freeze region needs a video file
    /// (freeze frames included), the others any picture of the clip's own.
    pub fn applies_to(self, clip: &Clip) -> bool {
        match self {
            // Masks are computed from the moving pictures of a video file.
            FxKind::FreezeRegion | FxKind::BackgroundRemoval => {
                clip.can_be_still() && matches!(clip.source, ct_model::ClipSource::Media { .. })
            }
            FxKind::MotionBlur => MotionBlur::supports(&clip.source),
            _ => has_visual_effects(&clip.source),
        }
    }

    pub fn is_active(self, fx: &VisualEffects) -> bool {
        match self {
            FxKind::ChromaKey => fx.chroma_key.is_some(),
            FxKind::BackgroundRemoval => fx.background_removal.is_some(),
            FxKind::Color => fx.color.is_some(),
            FxKind::Lut => fx.lut.is_some(),
            FxKind::Mask => fx.mask.is_some(),
            FxKind::FreezeRegion => fx.freeze.is_some(),
            FxKind::Corners => fx.corners.is_some(),
            FxKind::Border => fx.border.is_some(),
            FxKind::Shadow => fx.shadow.is_some(),
            FxKind::Glow => fx.glow.is_some(),
            FxKind::DeviceFrame => fx.device_frame.is_some(),
            FxKind::MotionBlur => fx.motion_blur.is_some(),
        }
    }

    pub fn remove(self, fx: &mut VisualEffects) {
        match self {
            FxKind::ChromaKey => fx.chroma_key = None,
            FxKind::BackgroundRemoval => fx.background_removal = None,
            FxKind::Color => fx.color = None,
            FxKind::Lut => fx.lut = None,
            FxKind::Mask => fx.mask = None,
            FxKind::FreezeRegion => fx.freeze = None,
            FxKind::Corners => fx.corners = None,
            FxKind::Border => fx.border = None,
            FxKind::Shadow => fx.shadow = None,
            FxKind::Glow => fx.glow = None,
            FxKind::DeviceFrame => fx.device_frame = None,
            FxKind::MotionBlur => fx.motion_blur = None,
        }
    }

    /// Sets the effect to its default settings. A LUT keeps its file (it has no
    /// default one), only its strength is reset; a freeze region keeps its frame.
    pub fn reset(self, fx: &mut VisualEffects) {
        match self {
            FxKind::ChromaKey => fx.chroma_key = Some(ChromaKey::default()),
            FxKind::BackgroundRemoval => fx.background_removal = Some(BackgroundRemoval::default()),
            FxKind::Color => fx.color = Some(ColorAdjust::NEUTRAL),
            FxKind::Lut => {
                if let Some(lut) = &mut fx.lut {
                    lut.strength = 1.0;
                }
            }
            FxKind::Mask => fx.mask = Some(Mask::default()),
            FxKind::FreezeRegion => {
                fx.freeze = Some(FreezeRegion {
                    frame: fx.freeze.map_or(Time::ZERO, |r| r.frame),
                    ..FreezeRegion::default()
                })
            }
            FxKind::Corners => fx.corners = Some(RoundedCorners::default()),
            FxKind::Border => fx.border = Some(Border::default()),
            FxKind::Shadow => fx.shadow = Some(DropShadow::default()),
            FxKind::Glow => fx.glow = Some(Glow::default()),
            FxKind::DeviceFrame => fx.device_frame = Some(DeviceFrame::default()),
            FxKind::MotionBlur => fx.motion_blur = Some(MotionBlur::default()),
        }
    }
}

/// What the drawer applies: an effect with its default settings or a color look
/// (index into [`COLOR_PRESETS`]). Also the payload dragged onto timeline clips.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FxPayload {
    Effect(FxKind),
    Look(usize),
}

impl FxPayload {
    /// Whether it can be put on `clip`.
    pub fn fits(self, clip: &Clip) -> bool {
        match self {
            FxPayload::Effect(kind) => kind.applies_to(clip),
            FxPayload::Look(_) => has_visual_effects(&clip.source),
        }
    }
}

/// Message id of a color look's name.
pub fn look_label(index: usize) -> String {
    format!("color-preset-{}", COLOR_PRESETS[index].0)
}

/// Localized description of why a LUT file cannot be used.
pub fn lut_error_text(err: &LutError) -> String {
    match err {
        LutError::NotFound => tr("fx-lut-error-missing"),
        LutError::Io(_) => tr("fx-lut-error-read"),
        LutError::OneDimensional => tr("fx-lut-error-1d"),
        LutError::MissingSize => tr("fx-lut-error-no-size"),
        LutError::TooLarge(size) => ct_i18n::tr!("fx-lut-error-too-large", size = *size as i64),
        LutError::TooSmall(size) => ct_i18n::tr!("fx-lut-error-too-small", size = *size as i64),
        LutError::Syntax { line } => ct_i18n::tr!("fx-lut-error-syntax", line = *line as i64),
        LutError::WrongCount { expected, found } => ct_i18n::tr!(
            "fx-lut-error-count",
            expected = *expected as i64,
            found = *found as i64
        ),
        LutError::BadDomain => tr("fx-lut-error-domain"),
    }
}

/// Asks for a `.cube` file and checks it; unusable files are reported and give `None`.
pub fn pick_lut(app: &mut EditorApp) -> Option<PathBuf> {
    let path = rfd::FileDialog::new()
        .set_title(tr("fx-lut-dialog"))
        .add_filter(tr("fx-lut-filter"), &["cube"])
        .add_filter(tr("dialog-filter-all"), &["*"])
        .pick_file()?;
    match app.scene_cache.lut_status(&path) {
        Ok(_) => Some(path),
        Err(err) => {
            app.notify(lut_error_text(&err), true);
            None
        }
    }
}

/// Applies `payload` to unlocked clips in `ids` that can have it, as one undo step.
/// Effects a clip has already keep their settings; a look replaces the color adjustment; a LUT
/// asks for its file first. A new freeze region freezes the frame under the playhead
/// (or the clip's first one) and, on a single clip, is edited on the canvas at once.
pub fn apply(app: &mut EditorApp, ids: &[ClipId], payload: FxPayload) {
    if app.is_focused_scope_locked() {
        return;
    }
    let ids: Vec<ClipId> = ids
        .iter()
        .copied()
        .filter(|id| {
            let timeline = &app.project().timeline;
            timeline.find(*id).is_some_and(|at| {
                let track = &timeline.tracks[at.track];
                !track.locked && payload.fits(&track.clips[at.index])
            })
        })
        .collect();
    if ids.is_empty() {
        let hint = match payload {
            FxPayload::Effect(FxKind::FreezeRegion) => "fx-freeze-video-only",
            _ => "visual-fx-select-clips",
        };
        app.notify(tr(hint), false);
        return;
    }
    let lut = match payload {
        FxPayload::Effect(FxKind::Lut) => match pick_lut(app) {
            Some(path) => Some(path),
            None => return,
        },
        _ => None,
    };
    let playhead = app.state.playhead;
    let added = app.edit("Visual effect", |p| {
        let mut added = Vec::new();
        for id in &ids {
            let r = p.timeline.find(*id).ok_or(EditError::NotFound)?;
            let clip = &mut p.timeline.tracks[r.track].clips[r.index];
            let frame = if clip.contains(playhead) {
                clip.source_time(playhead)
            } else {
                clip.source_in
            };
            let fx = &mut clip.effects;
            match payload {
                FxPayload::Look(index) => fx.color = Some(COLOR_PRESETS[index].1),
                FxPayload::Effect(FxKind::Lut) => {
                    let strength = fx.lut.as_ref().map_or(1.0, |l| l.strength);
                    fx.lut = lut.clone().map(|path| LutFilter { path, strength });
                }
                FxPayload::Effect(FxKind::FreezeRegion) if fx.freeze.is_none() => {
                    fx.freeze = Some(FreezeRegion {
                        frame,
                        ..FreezeRegion::default()
                    });
                    added.push(*id);
                }
                FxPayload::Effect(kind) if !kind.is_active(fx) => kind.reset(fx),
                FxPayload::Effect(_) => {}
            }
        }
        Ok(added)
    });
    // The new region is placed on the canvas right away (editing ends again unless
    // its clip is the only selected one).
    if let Some([id]) = added.as_deref() {
        super::picture_region::begin_edit(app, *id);
    }
}

pub fn show(ui: &mut Ui, app: &mut EditorApp, palette: &Palette) {
    ui.label(
        RichText::new(tr("visual-fx-hint"))
            .small()
            .color(palette.text_weak),
    );
    ui.add_space(6.0);
    let mut chosen = None;
    egui::ScrollArea::vertical().show(ui, |ui| {
        heading(ui, "visual-fx-effects", palette);
        for kind in FxKind::ALL {
            let response = effect_row(ui, kind, palette);
            if response.drag_started() {
                response.dnd_set_drag_payload(FxPayload::Effect(kind));
            }
            if response.clicked() {
                chosen = Some(FxPayload::Effect(kind));
            }
            ui.add_space(4.0);
        }
        ui.add_space(8.0);
        heading(ui, "visual-fx-looks", palette);
        let gap = 8.0;
        let width = ((ui.available_width() - 2.0 * gap) / 3.0).floor();
        let indices: Vec<usize> = (0..COLOR_PRESETS.len()).collect();
        for row in indices.chunks(3) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for &index in row {
                    let response = look_tile(ui, index, vec2(width, 62.0), palette);
                    if response.drag_started() {
                        response.dnd_set_drag_payload(FxPayload::Look(index));
                    }
                    if response.clicked() {
                        chosen = Some(FxPayload::Look(index));
                    }
                }
            });
            ui.add_space(gap);
        }
    });
    if let Some(payload) = chosen {
        let selection = app.state.selection.clone();
        apply(app, &selection, payload);
    }
}

fn heading(ui: &mut Ui, label: &str, palette: &Palette) {
    ui.label(RichText::new(tr(label)).strong().color(palette.text));
    ui.add_space(2.0);
}

/// Frame of a clickable, draggable drawer item.
fn item_frame(ui: &Ui, rect: Rect, response: &Response, palette: &Palette) {
    let painter = ui.painter();
    painter.rect_filled(rect, 6, palette.tab_hover);
    let stroke = if response.hovered() {
        Stroke::new(1.5, brand::ACCENT_HOVER)
    } else {
        Stroke::new(1.0, palette.border)
    };
    painter.rect_stroke(rect, 6, stroke, StrokeKind::Inside);
}

fn effect_row(ui: &mut Ui, kind: FxKind, palette: &Palette) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click_and_drag());
    let name = tr(kind.label());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &name));
    let response = response.on_hover_cursor(egui::CursorIcon::Grab);
    if !ui.is_rect_visible(rect) {
        return response;
    }
    item_frame(ui, rect, &response, palette);
    let painter = ui.painter_at(rect);
    let accent = if response.hovered() {
        brand::ACCENT_HOVER
    } else {
        palette.text
    };
    painter.text(
        rect.left_center() + vec2(22.0, 0.0),
        Align2::CENTER_CENTER,
        kind.icon(),
        FontId::proportional(20.0),
        accent,
    );
    let left = rect.left() + 44.0;
    let width = rect.right() - left - 8.0;
    painter.text(
        egui::pos2(left, rect.top() + 14.0),
        Align2::LEFT_CENTER,
        &name,
        FontId::proportional(13.0),
        palette.text,
    );
    let mut job = LayoutJob::simple(
        tr(kind.hint()),
        FontId::proportional(11.0),
        palette.text_weak,
        width,
    );
    job.wrap.max_rows = 1;
    let galley = painter.layout_job(job);
    painter.galley(
        egui::pos2(left, rect.top() + 25.0),
        galley,
        palette.text_weak,
    );
    response
}

/// Sample colors (skin, sky, foliage, sun, grey) shown through a look.
const LOOK_SAMPLES: [[f32; 3]; 5] = [
    [0.86, 0.64, 0.52],
    [0.36, 0.6, 0.88],
    [0.38, 0.66, 0.34],
    [0.95, 0.8, 0.32],
    [0.55, 0.55, 0.55],
];

/// The look's color adjustment as the renderer applies it.
pub fn look_style(adjust: &ColorAdjust) -> ct_render::ColorStyle {
    ct_render::ColorStyle {
        brightness: adjust.brightness,
        contrast: adjust.contrast,
        saturation: adjust.saturation,
        temperature: adjust.temperature,
        gamma: adjust.gamma,
    }
}

fn look_tile(ui: &mut Ui, index: usize, size: egui::Vec2, palette: &Palette) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let name = tr(&look_label(index));
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &name));
    let response = response.on_hover_cursor(egui::CursorIcon::Grab);
    if !ui.is_rect_visible(rect) {
        return response;
    }
    item_frame(ui, rect, &response, palette);
    let painter = ui.painter_at(rect);
    let swatch = Rect::from_min_size(
        rect.min + vec2(6.0, 6.0),
        vec2(rect.width() - 12.0, rect.height() - 28.0),
    );
    let style = look_style(&COLOR_PRESETS[index].1);
    let stripe = swatch.width() / LOOK_SAMPLES.len() as f32;
    for (i, sample) in LOOK_SAMPLES.iter().enumerate() {
        let [r, g, b] = style.apply(*sample).map(|v| (v * 255.0).round() as u8);
        let x = swatch.left() + i as f32 * stripe;
        painter.rect_filled(
            Rect::from_min_max(
                egui::pos2(x, swatch.top()),
                egui::pos2(x + stripe, swatch.bottom()),
            ),
            0,
            Color32::from_rgb(r, g, b),
        );
    }
    painter.text(
        rect.center_bottom() - vec2(0.0, 11.0),
        Align2::CENTER_CENTER,
        &name,
        FontId::proportional(11.5),
        palette.text,
    );
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use ct_model::{Annotation, ClipSource, MediaId, Speed};

    fn clip(source: ClipSource, source_len: Option<Time>) -> Clip {
        Clip::new(
            Time::ZERO,
            Time::from_seconds(2.0),
            source,
            Time::ZERO,
            source_len,
        )
    }

    fn media(video: bool, audio: bool) -> ClipSource {
        ClipSource::Media {
            media: MediaId(1),
            video_stream: video.then_some(0),
            audio_stream: audio.then_some(1),
        }
    }

    #[test]
    fn freeze_regions_go_on_video_files_only() {
        let length = Some(Time::from_seconds(10.0));
        let video = clip(media(true, true), length);
        let mut still = video.clone();
        still.speed = Speed::STILL;
        still.source = media(true, false);
        let picture = clip(media(true, false), None);
        let sound = clip(media(false, true), length);
        let color = clip(ClipSource::Color([255, 0, 0, 255]), None);
        let group = clip(ClipSource::Group(Box::default()), length);
        let text = clip(
            ClipSource::Annotation(Box::new(Annotation::text("Hi"))),
            None,
        );
        // Background removal is computed from the moving pictures of a video file too.
        let video_only = [FxKind::FreezeRegion, FxKind::BackgroundRemoval];
        for freeze in video_only {
            assert!(freeze.applies_to(&video) && freeze.applies_to(&still));
            for other in [&picture, &sound, &color, &text, &group] {
                assert!(
                    !freeze.applies_to(other),
                    "{freeze:?} on {:?}",
                    other.source
                );
            }
        }
        // The other effects go on every clip with a picture of its own.
        for kind in FxKind::ALL.into_iter().filter(|k| !video_only.contains(k)) {
            for c in [&video, &still, &picture, &color] {
                assert!(kind.applies_to(c), "{kind:?} on {:?}", c.source);
            }
            assert!(!kind.applies_to(&sound) && !kind.applies_to(&text));
        }
    }

    #[test]
    fn the_freeze_region_is_listed_after_the_mask() {
        let at = |kind| FxKind::ALL.iter().position(|k| *k == kind).unwrap();
        assert_eq!(at(FxKind::FreezeRegion), at(FxKind::Mask) + 1);
    }

    #[test]
    fn every_kind_adds_and_removes_its_own_effect() {
        // A LUT needs a file first.
        for kind in FxKind::ALL.into_iter().filter(|k| *k != FxKind::Lut) {
            let mut fx = VisualEffects::default();
            kind.reset(&mut fx);
            assert!(kind.is_active(&fx), "{kind:?}");
            let mut others = FxKind::ALL.into_iter().filter(|k| *k != kind);
            assert!(others.all(|k| !k.is_active(&fx)), "{kind:?}");
            kind.remove(&mut fx);
            assert!(fx.is_empty(), "{kind:?}");
        }
    }

    #[test]
    fn resetting_a_freeze_region_keeps_its_frame() {
        let mut fx = VisualEffects {
            freeze: Some(FreezeRegion {
                rect: [0.0, 0.0, 0.5, 0.5],
                feather: 12.0,
                frame: Time::from_seconds(3.0),
                ..FreezeRegion::default()
            }),
            ..VisualEffects::default()
        };
        FxKind::FreezeRegion.reset(&mut fx);
        assert_eq!(
            fx.freeze,
            Some(FreezeRegion {
                frame: Time::from_seconds(3.0),
                ..FreezeRegion::default()
            })
        );
    }
}
