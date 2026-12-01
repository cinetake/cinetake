//! Exact saved crop metadata; no clamped, sampled or eligible-crop assertion.
use super::ClipPoseValue;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipCrop {
    Constant {
        /// Raw saved left/top/right/bottom fractions, including finite legacy values.
        value: [ClipPoseValue; 4],
    },
    /// Any authored keys exist; no key contents or curve validity is inspected.
    Custom {},
    Invalid {},
}
