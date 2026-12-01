//! Local session DTOs are independent of project schema and outgoing declarations.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Canvas {
    pub width: u32,
    pub height: u32,
    pub frame_num: u32,
    pub frame_den: u32,
    pub sample_rate: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PlannedShot {
    pub id: String,
    pub revision: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Plan {
    pub package_id: String,
    pub project_ref: String,
    pub revision: String,
    pub content_key: [u8; 32],
    pub canvas: Canvas,
    pub shots: Vec<PlannedShot>,
    /// Exact admitted metadata, retained for explicit reopening of the guide.
    /// The caller must revalidate B3 admission and the known-field projection.
    pub raw: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RenderedContent {
    pub content_hash: [u8; 32],
    pub render_key: [u8; 32],
    pub sha256: [u8; 32],
    pub bytes: u64,
    pub canvas: Canvas,
    /// Exact audited output metadata; interpretation remains with its owner.
    pub metadata: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct VersionRecord {
    pub version: u64,
    pub source_keys: Vec<[u8; 32]>,
    pub content: RenderedContent,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TakeRecord {
    pub id: String,
    pub shot_id: String,
    pub shot_revision: String,
    pub number: u64,
    pub recorded_at: Option<String>,
    pub canvas: Canvas,
    pub completed: bool,
    pub kept: bool,
    pub preferred: bool,
    pub versions: Vec<VersionRecord>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ContentInput {
    pub take_id: String,
    pub source_key: [u8; 32],
    pub content: RenderedContent,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BasedOn {
    pub package_id: String,
    pub project_ref: String,
    pub revision: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PublicationItem {
    pub input: ContentInput,
    pub version: u64,
    pub shot_id: String,
    pub shot_revision: String,
    pub number: u64,
    pub recorded_at: String,
    pub preferred: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PublicationPlan {
    /// Any intervening durable change invalidates a previously reviewed plan.
    pub sequence: u64,
    pub based_on: BasedOn,
    pub items: Vec<PublicationItem>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PendingPublication {
    pub id: String,
    pub destination: PathBuf,
    pub plan: PublicationPlan,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", deny_unknown_fields)]
pub(crate) enum PublicationOutcome {
    Published {
        bytes: u64,
        sha256: [u8; 32],
    },
    /// Only an observed non-publication permits abandoning proposed versions.
    NotPublished,
    /// Explicit uncertainty resolution. This reserves possibly escaped versions
    /// without claiming that any archive exists or inventing archive identity.
    AssumedPublished {
        explanation: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PublicationRecord {
    pub pending: PendingPublication,
    pub outcome: PublicationOutcome,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct State {
    pub session_id: String,
    pub sequence: u64,
    pub plan: Plan,
    pub takes: Vec<TakeRecord>,
    pub pending: Option<PendingPublication>,
    pub publications: Vec<PublicationRecord>,
}

#[derive(Clone, Debug)]
pub(crate) struct TakePaths {
    pub directory: PathBuf,
    pub project: PathBuf,
    pub recordings: PathBuf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BindingStatus {
    Current,
    Revised,
    Removed,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Header {
    pub format: String,
    pub version: u32,
    pub session_id: String,
    pub plan: Plan,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "event", deny_unknown_fields)]
pub(super) enum Event {
    Reserved {
        take: TakeRecord,
    },
    Started {
        take_id: String,
        recorded_at: String,
    },
    Completed {
        take_id: String,
    },
    Kept {
        take_id: String,
        kept: bool,
    },
    Preferred {
        take_id: String,
    },
    PreferenceCleared {
        shot_id: String,
    },
    PlanUpdated {
        plan: Box<Plan>,
    },
    PublicationPending {
        pending: PendingPublication,
    },
    PublicationFinished {
        id: String,
        outcome: PublicationOutcome,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Entry {
    pub sequence: u64,
    pub previous: [u8; 32],
    pub event: Event,
}
