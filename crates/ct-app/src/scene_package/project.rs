//! Admission of Scene Package projects under the reader profile `project-cut-1`:
//! a finished video handed over for cutting, the picture of each scene as one clip.
//!
//! `validate` and `read` are the decision and its typed result, and `import::plan`
//! says what an import creates. `staging` writes an admitted package into a private
//! directory; `confined` has a confined process check its media there and write the
//! editing copies, and `media` is the verdict on what that process measured. Nothing
//! here creates a project or shows anything, and this process decodes no medium.
pub mod adapter;
mod archive;
pub mod confined;
mod controller;
pub mod copies;
#[cfg(test)]
mod fixtures;
pub mod import;
pub mod job;
mod manifest;
/// Provenance and the marking of exports, on imported packages.
#[cfg(all(test, windows))]
mod marking;
pub mod media;
mod panel;
pub mod staging;

pub use controller::{
    Review as ImportReview, can_open, close, enabled, open, open_path, take_dropped, update,
};
pub use panel::show_window;

pub use super::reader::{
    InventoryFile,
    archive::{Phase, Progress},
    report::{Issue, Report, Severity},
};
pub use archive::{Admitted, read};
pub use manifest::{
    Approximation, AssertedBy, Asserter, AudioFormat, Canvas, CaptionStyle, CaptionTrack, Chapter,
    Cue, Disclosure, Format, Manifest, Medium, PictureItem, PictureTrack, Provenance,
    ProvenanceStatus, Review, Rights, Segment, SoundItem, SoundRole, SoundTrack, Stream,
    Transition, TransitionKind, validate,
};
