//! Whole-project watermark operations remain available inside locked groups.
use crate::app::EditorApp;
use ct_engine::watermark::WatermarkError;
use ct_i18n::tr;
use ct_model::project::{Anchor, Watermark};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Add,
    Choose,
    Remove,
    Show,
    Hide,
    Anchor(Anchor),
}
impl Command {
    pub const ALL: &'static [Self] = &[
        Self::Add,
        Self::Choose,
        Self::Remove,
        Self::Show,
        Self::Hide,
        Self::Anchor(Anchor::TopLeft),
        Self::Anchor(Anchor::TopRight),
        Self::Anchor(Anchor::BottomLeft),
        Self::Anchor(Anchor::BottomRight),
        Self::Anchor(Anchor::Center),
    ];
    pub fn stable_id(self) -> String {
        match self {
            Self::Add => "watermark.add".into(),
            Self::Choose => "watermark.choose".into(),
            Self::Remove => "watermark.remove".into(),
            Self::Show => "watermark.show".into(),
            Self::Hide => "watermark.hide".into(),
            Self::Anchor(anchor) => format!("watermark.{}", super::anchor_label(anchor)),
        }
    }
    pub fn label(self) -> String {
        match self {
            Self::Add => tr("watermark-add"),
            Self::Choose => tr("palette-watermark-choose"),
            Self::Remove => tr("watermark-remove"),
            Self::Show => tr("palette-watermark-show"),
            Self::Hide => tr("palette-watermark-hide"),
            Self::Anchor(anchor) => ct_i18n::tr!(
                "palette-named-command",
                category = tr("prop-watermark"),
                name = tr(super::anchor_label(anchor))
            ),
        }
    }
    pub fn enabled(self, app: &EditorApp) -> bool {
        let watermark = app.root_project().settings.watermark.as_ref();
        match self {
            Self::Add => watermark.is_none(),
            Self::Choose | Self::Remove => watermark.is_some(),
            Self::Show => watermark.is_some_and(|wm| !wm.enabled),
            Self::Hide => watermark.is_some_and(|wm| wm.enabled),
            Self::Anchor(anchor) => watermark.is_some_and(|wm| wm.anchor != anchor),
        }
    }
    pub fn execute(self, app: &mut EditorApp) {
        if !self.enabled(app) {
            return;
        }
        if matches!(self, Self::Add | Self::Choose) {
            if let Some(path) = super::pick_image() {
                choose_image_path(app, path);
            }
            return;
        }
        app.finish_live_edit();
        app.edit_root(&self.label(), |project| {
            if self == Self::Remove {
                project.settings.watermark = None;
            } else if let Some(watermark) = &mut project.settings.watermark {
                match self {
                    Self::Show | Self::Hide => watermark.enabled = self == Self::Show,
                    Self::Anchor(anchor) => watermark.anchor = anchor,
                    _ => {}
                }
            }
            Ok(())
        });
    }
}

/// Validates the selected image before changing the root project or creating history.
pub fn choose_image_path(app: &mut EditorApp, path: PathBuf) -> bool {
    if let Err(error) = app.scene_cache.watermark.status(&path) {
        let message = match error {
            WatermarkError::NotFound => tr("watermark-missing"),
            WatermarkError::Unreadable(_) => tr("watermark-unreadable"),
        };
        app.notify(message, true);
        return false;
    }
    let command = if app.root_project().settings.watermark.is_some() {
        Command::Choose
    } else {
        Command::Add
    };
    app.finish_live_edit();
    app.edit_root(&command.label(), |project| {
        if let Some(watermark) = &mut project.settings.watermark {
            watermark.path = path;
        } else {
            project.settings.watermark = Some(Watermark {
                path,
                ..Watermark::default()
            });
        }
        Ok(())
    })
    .is_some()
}
