//! What the editor says before an export about the marking of synthetic media.
//!
//! The marking itself is the engine's (`ct_engine::export::marking`): it is computed
//! from the project for exactly what a job exports and written into the file's
//! metadata. Here is what the person is told beforehand: that the export contains
//! synthetic media, that the marking was switched off, or that the chosen format
//! cannot carry it or carries the comment alone.

use ct_engine::export::{ExportJob, Marking, marking};
use ct_media::MetadataSupport;
use ct_model::{Project, Time};

/// The marking of one export and what becomes of it in the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outlook {
    /// What the export counts as synthetic; empty when nothing.
    pub marking: Marking,
    /// What the container keeps of a file's metadata.
    pub support: MetadataSupport,
    /// Whether the marking is switched on for this export.
    pub on: bool,
}

/// What is said about an [`Outlook`], most important first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Said {
    /// The export contains synthetic media and the file says so.
    Marked,
    /// The marking is switched off: the file says nothing.
    Off,
    /// The format cannot carry the marking of the synthetic media in this export.
    Impossible,
    /// The format carries the marking as its comment alone.
    CommentOnly,
}

impl Said {
    pub fn message(self) -> &'static str {
        match self {
            Self::Marked => "export-marking-found",
            Self::Off => "export-marking-off",
            Self::Impossible => "export-marking-impossible",
            Self::CommentOnly => "export-marking-comment-only",
        }
    }

    /// Whether the file ends up without the marking it would owe.
    pub fn is_warning(self) -> bool {
        matches!(self, Self::Off | Self::Impossible)
    }
}

impl Outlook {
    pub fn of(project: &Project, job: &ExportJob) -> Self {
        Self {
            marking: marking::of_job(project, job),
            support: job.mux.container.metadata(),
            on: job.mark_synthetic,
        }
    }

    /// What there is to say, in the order it is said. Switching the marking off is
    /// said also when the export counts nothing synthetic: the person chose it.
    pub fn said(&self) -> Vec<Said> {
        let synthetic = self.marking.is_synthetic();
        let mut said = Vec::new();
        if !self.on {
            said.push(Said::Off);
        }
        if synthetic && self.support == MetadataSupport::Nothing {
            said.push(Said::Impossible);
        } else if synthetic && self.on {
            said.push(Said::Marked);
            if self.support == MetadataSupport::CommentOnly {
                said.push(Said::CommentOnly);
            }
        }
        said
    }

    /// The reasons as they are shown and written: joined with a comma.
    pub fn reasons(&self) -> String {
        self.marking.reasons.join(", ")
    }

    pub fn words(&self, said: Said) -> String {
        ct_i18n::tr!(said.message(), reasons = self.reasons())
    }
}

/// The marking a single exported picture would owe, which a PNG cannot carry:
/// the reasons, or `None` when the frame at `at` shows nothing synthetic.
pub fn of_picture(project: &Project, at: Time) -> Option<String> {
    let marking = marking::of_frame(project, at);
    marking.is_synthetic().then(|| marking.reasons.join(", "))
}
