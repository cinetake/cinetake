//! The cover cannot be used as a capture target or outlive its borrowed target.

use super::{OwnedWindow, Role, native};

pub struct OwnedCover<'target> {
    window: OwnedWindow,
    target: &'target OwnedWindow,
}

impl<'target> OwnedCover<'target> {
    pub fn open(target: &'target OwnedWindow) -> Result<Self, String> {
        target.validate()?;
        let cover = Self {
            window: OwnedWindow::open_role(Role::Cover)?,
            target,
        };
        cover.validate()?;
        native::flush_presentation()?;
        Ok(cover)
    }

    pub fn target(&self) -> &OwnedWindow {
        self.target
    }

    pub fn validate(&self) -> Result<(), String> {
        self.target.validate()?;
        self.window.validate()?;
        if self.target.handle() == self.window.handle() {
            return Err("owned cover and capture target must have distinct identities".into());
        }
        crate::coverage::validate(
            native::physical_geometry(self.target.handle())?,
            native::physical_geometry(self.window.handle())?,
        )
    }

    pub fn close(self) -> Result<(), String> {
        self.window.close()
    }
}
