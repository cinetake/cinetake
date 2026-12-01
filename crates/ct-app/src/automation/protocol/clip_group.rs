//! Raw direct Group observations only, without an adoption or validity promise.
use super::{MediaNullable, TimelineEndInfo, U64};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipGroupInfo {
    NotGroup {},
    Group {
        track_count: U64,
        clip_count: U64,
        canvas_override: MediaNullable<[u32; 2]>,
        timeline_end: TimelineEndInfo,
    },
}
