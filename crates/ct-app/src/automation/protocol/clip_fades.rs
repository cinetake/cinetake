//! Raw saved audio fade durations, not their fitted DSP lengths or eligibility.
use super::I64;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipAudioFades {
    pub fade_in: I64,
    pub fade_out: I64,
}
