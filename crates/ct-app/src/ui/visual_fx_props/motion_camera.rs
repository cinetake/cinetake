//! A discrete opt-in, separate from the live exposure gesture.
use crate::ui::visual_fx::{FxKind, commands::Command};
use crate::{EditorApp, scoped_editor::EditorOwner};
use ct_model::{ClipId, EditError, Time};
use egui::Ui;

#[derive(Clone, PartialEq, Eq)]
struct Identity {
    owner: EditorOwner,
    document: u64,
    epoch: u64,
    focus: Vec<ClipId>,
    clip: ClipId,
}

#[derive(Clone)]
struct Interaction {
    identity: Identity,
    serial: u64,
    opening: Option<Stamp>,
}

#[derive(Clone)]
struct Stamp {
    identity: Identity,
    revision: u64,
    exposure: Time,
    include_camera: bool,
}

impl Stamp {
    fn capture(app: &EditorApp, id: ClipId) -> Option<Self> {
        if app.state.selection.as_slice() != [id] {
            return None;
        }
        let blur = app.project().timeline.clip(id)?.effects.motion_blur?;
        Some(Self {
            identity: Identity {
                owner: app.doc.editor.owner(),
                document: app.doc.instance_id(),
                epoch: app.doc.editor.identity_epoch(),
                focus: app.doc.editor.path().to_vec(),
                clip: id,
            },
            revision: app.doc.editor.revision(),
            exposure: blur.exposure,
            include_camera: blur.include_camera,
        })
    }

    fn current(&self, app: &EditorApp) -> bool {
        let Some(current) = Self::capture(app, self.identity.clip) else {
            return false;
        };
        self.identity == current.identity
            && self.revision == current.revision
            && self.exposure == current.exposure
            && self.include_camera == current.include_camera
            && Command::Reset(FxKind::MotionBlur).enabled(app)
    }

    fn set(&self, app: &mut EditorApp, include_camera: bool) {
        if include_camera == self.include_camera || !self.current(app) {
            return;
        }
        // A duration drag/typing is its own existing history entry. Only a real
        // camera-option change finishes it; equality never finishes other typing.
        app.finish_live_edit();
        if !self.current(app) {
            return;
        }
        let id = self.identity.clip;
        let label = if include_camera {
            "fx-motion-include-camera"
        } else {
            "fx-motion-exclude-camera"
        };
        app.edit(&ct_i18n::tr(label), |project| {
            let at = project.timeline.find(id).ok_or(EditError::NotFound)?;
            let track = &mut project.timeline.tracks[at.track];
            if track.locked {
                return Err(EditError::Locked);
            }
            let blur = track.clips[at.index]
                .effects
                .motion_blur
                .as_mut()
                .ok_or(EditError::NotFound)?;
            // Do not recreate an effect or write a cached complete MotionBlur.
            if blur.exposure != self.exposure || blur.include_camera != self.include_camera {
                return Err(EditError::Nothing);
            }
            blur.include_camera = include_camera;
            Ok(())
        });
    }
}

pub(super) fn show(ui: &mut Ui, app: &mut EditorApp, id: ClipId) {
    let Some(stamp) = Stamp::capture(app, id) else {
        return;
    };
    // One slot per Properties surface; keep the strong owner to distinguish
    // equal-numbered editor replacements. Revision intentionally is NOT widget
    // identity, so accepted exposure movements don't steal keyboard focus.
    let slot = ui.make_persistent_id("motion_camera_owner");
    let serial = ui.ctx().data_mut(|data| {
        let previous = data.get_temp::<Interaction>(slot);
        let interaction = match previous {
            Some(previous) if previous.identity == stamp.identity => previous,
            Some(previous) => Interaction {
                identity: stamp.identity.clone(),
                serial: previous.serial.checked_add(1)?,
                opening: None,
            },
            None => Interaction {
                identity: stamp.identity.clone(),
                serial: 0,
                opening: None,
            },
        };
        let serial = interaction.serial;
        data.insert_temp(slot, interaction);
        Some(serial)
    });
    let mut include_camera = stamp.include_camera;
    let response = ui
        .push_id(("motion_camera", serial), |ui| {
            ui.add_enabled(
                serial.is_some() && stamp.current(app),
                egui::Checkbox::new(&mut include_camera, ct_i18n::tr("fx-motion-include-camera")),
            )
        })
        .inner
        .on_hover_text(ct_i18n::tr("fx-motion-camera-scope"));
    let authority = ui.ctx().data_mut(|data| {
        let mut interaction = data.get_temp::<Interaction>(slot)?;
        if interaction.identity != stamp.identity {
            return None;
        }
        if response.is_pointer_button_down_on() {
            interaction.opening.get_or_insert_with(|| stamp.clone());
        }
        let authority = response
            .changed()
            .then(|| interaction.opening.take().unwrap_or_else(|| stamp.clone()));
        if !response.is_pointer_button_down_on() {
            interaction.opening = None;
        }
        data.insert_temp(slot, interaction);
        authority
    });
    if let Some(authority) = authority
        && ui.is_enabled()
    {
        authority.set(app, include_camera);
    }
}

pub(crate) fn available(app: &EditorApp, include_camera: bool) -> bool {
    let [id] = app.state.selection.as_slice() else {
        return false;
    };
    Stamp::capture(app, *id)
        .is_some_and(|stamp| stamp.include_camera != include_camera && stamp.current(app))
}

pub(crate) fn set_selected(app: &mut EditorApp, include_camera: bool) {
    let [id] = app.state.selection.as_slice() else {
        return;
    };
    if let Some(stamp) = Stamp::capture(app, *id) {
        stamp.set(app, include_camera);
    }
}
