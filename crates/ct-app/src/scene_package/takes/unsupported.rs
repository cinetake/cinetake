//! The private guided recording workflow is not enabled on other platforms.
#[derive(Default)]
pub struct Review;
impl Review {
    pub fn is_busy(&self) -> bool {
        false
    }
    pub fn is_reviewing(&self) -> bool {
        false
    }
}
pub fn can_open(_: &crate::EditorApp) -> bool {
    false
}
pub fn open(_: &mut crate::EditorApp) {}
pub fn update(_: &mut crate::EditorApp, _: &egui::Context) {}
pub fn selection_changed(_: &mut crate::EditorApp) {}
pub fn show_window(_: &mut crate::EditorApp, _: &egui::Context) {}
