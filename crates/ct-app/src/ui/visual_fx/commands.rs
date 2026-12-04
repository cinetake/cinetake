//! Named effect lifecycle operations; parameter drags remain live edits.
use super::{FxKind, lut_error_text, pick_lut};
use crate::{app::EditorApp, ui::properties::commands::selected_clip};
use ct_i18n::tr;
use ct_model::EditError;
use std::path::PathBuf;

mod presets;
pub use presets::Preset;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Reset(FxKind),
    Remove(FxKind),
    Preset(Preset),
    ChooseLut,
    EditFreeze,
    FinishFreeze,
    SampleFreeze,
    SetMotionCamera(bool),
    SetMotionContent(bool),
    /// Stops computing background removal masks (also the waiting ones).
    CancelMasks,
    /// Asks again for the selected clip's mask after it failed or was cancelled.
    RetryMask,
}

impl Command {
    pub const ALL: &'static [Self] = &[
        Self::Reset(FxKind::ChromaKey),
        Self::Remove(FxKind::ChromaKey),
        Self::Reset(FxKind::BackgroundRemoval),
        Self::Remove(FxKind::BackgroundRemoval),
        Self::CancelMasks,
        Self::RetryMask,
        Self::Reset(FxKind::Color),
        Self::Remove(FxKind::Color),
        Self::Reset(FxKind::Lut),
        Self::Remove(FxKind::Lut),
        Self::Reset(FxKind::Mask),
        Self::Remove(FxKind::Mask),
        Self::Reset(FxKind::FreezeRegion),
        Self::Remove(FxKind::FreezeRegion),
        Self::Reset(FxKind::Corners),
        Self::Remove(FxKind::Corners),
        Self::Reset(FxKind::Border),
        Self::Remove(FxKind::Border),
        Self::Reset(FxKind::Shadow),
        Self::Remove(FxKind::Shadow),
        Self::Reset(FxKind::Glow),
        Self::Remove(FxKind::Glow),
        Self::Reset(FxKind::DeviceFrame),
        Self::Remove(FxKind::DeviceFrame),
        Self::Reset(FxKind::MotionBlur),
        Self::Remove(FxKind::MotionBlur),
        Self::ChooseLut,
        Self::EditFreeze,
        Self::FinishFreeze,
        Self::SampleFreeze,
        Self::SetMotionCamera(true),
        Self::SetMotionCamera(false),
        Self::SetMotionContent(true),
        Self::SetMotionContent(false),
        Self::Preset(Preset::KeyGreen),
        Self::Preset(Preset::KeyBlue),
        Self::Preset(Preset::MaskRectangle),
        Self::Preset(Preset::MaskEllipse),
        Self::Preset(Preset::MaskNormal),
        Self::Preset(Preset::MaskInverted),
        Self::Preset(Preset::FreezeRectangle),
        Self::Preset(Preset::FreezeEllipse),
        Self::Preset(Preset::Laptop),
        Self::Preset(Preset::Monitor),
        Self::Preset(Preset::Phone),
        Self::Preset(Preset::Tablet),
        Self::Preset(Preset::Browser),
        Self::Preset(Preset::DeviceLight),
        Self::Preset(Preset::DeviceDark),
    ];
    pub fn stable_id(self) -> String {
        match self {
            Self::Reset(kind) => format!("visual.reset.{}", kind.label()),
            Self::Remove(kind) => format!("visual.remove.{}", kind.label()),
            Self::Preset(preset) => format!("visual.preset.{}", preset.id()),
            Self::ChooseLut => "visual.lut.choose".into(),
            Self::EditFreeze => "visual.freeze.edit".into(),
            Self::FinishFreeze => "visual.freeze.done".into(),
            Self::SampleFreeze => "visual.freeze.sample".into(),
            Self::SetMotionCamera(true) => "visual.motion-blur.camera.include".into(),
            Self::SetMotionCamera(false) => "visual.motion-blur.camera.exclude".into(),
            Self::SetMotionContent(true) => "visual.motion-blur.content.include".into(),
            Self::SetMotionContent(false) => "visual.motion-blur.content.exclude".into(),
            Self::CancelMasks => "visual.background-removal.cancel".into(),
            Self::RetryMask => "visual.background-removal.retry".into(),
        }
    }
    pub fn label(self) -> String {
        match self {
            Self::Reset(kind) => ct_i18n::tr!("palette-visual-reset", effect = tr(kind.label())),
            Self::Remove(kind) => ct_i18n::tr!("palette-visual-remove", effect = tr(kind.label())),
            Self::Preset(preset) => preset.label(),
            Self::ChooseLut => tr("palette-visual-choose-lut"),
            Self::EditFreeze => tr("palette-visual-edit-freeze"),
            Self::FinishFreeze => tr("palette-visual-finish-freeze"),
            Self::SampleFreeze => tr("fx-freeze-use-playhead"),
            Self::SetMotionCamera(true) => tr("fx-motion-include-camera"),
            Self::SetMotionCamera(false) => tr("fx-motion-exclude-camera"),
            Self::SetMotionContent(true) => tr("fx-motion-include-content"),
            Self::SetMotionContent(false) => tr("fx-motion-exclude-content"),
            Self::CancelMasks => tr("fx-bgr-cancel"),
            Self::RetryMask => tr("fx-bgr-retry"),
        }
    }
    fn motion_option(
        self,
    ) -> Option<(
        crate::ui::visual_fx_props::motion_camera::MotionOption,
        bool,
    )> {
        use crate::ui::visual_fx_props::motion_camera::MotionOption;
        match self {
            Self::SetMotionCamera(value) => Some((MotionOption::Camera, value)),
            Self::SetMotionContent(value) => Some((MotionOption::Content, value)),
            _ => None,
        }
    }
    pub fn enabled(self, app: &EditorApp) -> bool {
        if let Some((option, value)) = self.motion_option() {
            return crate::ui::visual_fx_props::motion_camera::available(app, option, value);
        }
        if self == Self::FinishFreeze {
            return app.state.canvas.region_edit.is_some();
        }
        if self == Self::CancelMasks {
            return app.mask_analysis.busy();
        }
        let Some(clip) = selected_clip(app) else {
            return false;
        };
        if self == Self::RetryMask {
            return FxKind::BackgroundRemoval.is_active(&clip.effects)
                && matches!(
                    crate::mask_analysis::clip_status(app, clip.id),
                    crate::mask_analysis::ClipMask::Failed(_)
                );
        }
        let kind = match self {
            Self::Reset(kind) | Self::Remove(kind) => kind,
            Self::Preset(preset) => preset.kind(),
            Self::ChooseLut => FxKind::Lut,
            _ => FxKind::FreezeRegion,
        };
        kind.applies_to(clip)
            && kind.is_active(&clip.effects)
            && (self != Self::SampleFreeze || clip.contains(app.state.playhead))
            && (self != Self::EditFreeze || !crate::ui::picture_region::owns_canvas(app, clip.id))
    }
    pub fn execute(self, app: &mut EditorApp) {
        if !self.enabled(app) {
            return;
        }
        if let Some((option, value)) = self.motion_option() {
            crate::ui::visual_fx_props::motion_camera::set_selected(app, option, value);
            return;
        }
        if self == Self::CancelMasks {
            app.mask_analysis.cancel_all();
            return;
        }
        if self == Self::RetryMask {
            let id = selected_clip(app).unwrap().id;
            crate::mask_analysis::retry(app, id);
            return;
        }
        app.finish_live_edit();
        if self == Self::FinishFreeze {
            app.state.canvas.region_edit = None;
            return;
        }
        if self == Self::ChooseLut {
            if let Some(path) = pick_lut(app) {
                choose_lut_path(app, path);
            }
            return;
        }
        let clip = selected_clip(app).unwrap();
        let (id, frame) = (clip.id, clip.source_time(app.state.playhead));
        if self == Self::EditFreeze {
            crate::ui::picture_region::begin_edit(app, id);
            return;
        }
        app.edit(&self.label(), |project| {
            let at = project.timeline.find(id).ok_or(EditError::NotFound)?;
            let effects = &mut project.timeline.tracks[at.track].clips[at.index].effects;
            match self {
                Self::Reset(kind) => kind.reset(effects),
                Self::Remove(kind) => kind.remove(effects),
                Self::Preset(preset) => preset.apply(effects),
                Self::SampleFreeze => {
                    if let Some(region) = &mut effects.freeze {
                        region.frame = frame;
                    }
                }
                _ => {}
            }
            Ok(())
        });
        crate::ui::picture_region::sync(app);
    }
}

/// Shared validated continuation of the native picker, also usable by fixture tests.
pub fn choose_lut_path(app: &mut EditorApp, path: PathBuf) -> bool {
    if !Command::ChooseLut.enabled(app) {
        return false;
    }
    if let Err(error) = app.scene_cache.lut_status(&path) {
        app.notify(lut_error_text(&error), true);
        return false;
    }
    let id = selected_clip(app).unwrap().id;
    app.finish_live_edit();
    app.edit(&Command::ChooseLut.label(), |project| {
        let at = project.timeline.find(id).ok_or(EditError::NotFound)?;
        let lut = project.timeline.tracks[at.track].clips[at.index]
            .effects
            .lut
            .as_mut()
            .ok_or(EditError::Nothing)?;
        lut.path = path;
        Ok(())
    })
    .is_some()
}
