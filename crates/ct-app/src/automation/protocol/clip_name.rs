//! Require the rename field without changing its public Option or wire values.
use serde::{Deserialize, Deserializer};

// With no serde(default), deserialize_with makes a missing field an error in
// the derived map visitor. Present null and strings retain ordinary Option
// decoding; serialization and project Clip.name persistence are untouched.
pub(super) fn required<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<String>, D::Error> {
    Option::<String>::deserialize(deserializer)
}

#[cfg(test)]
#[path = "clip_name/tests.rs"]
mod tests;
