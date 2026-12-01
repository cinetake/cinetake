//! Admission stages shared by the Scene Package reader profiles.
//!
//! `shotlist-meta-1` and `project-cut-1` read the same container, the same strict
//! JSON, the same common members and the same media declarations. The schema of a
//! kind, its semantic rules and the profile decisions live with each reader.

use serde_json::Value;

pub mod archive;
pub mod features;
pub mod json;
mod number;
pub mod report;
pub mod schema;
pub mod semantic;
#[cfg(test)]
mod tests;

pub const MAX_SAFE: u64 = (1 << 53) - 1;

/// Where the shared stages decide or report differently for the two readers.
///
/// The reports of `shotlist-meta-1` are kept as that reader was accepted with them.
/// `project-cut-1` has to accept exactly what the format's reference validator
/// accepts, with the same codes. Everything not listed here is the same for both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialect {
    /// Reports extension namespaces and invalid media members individually, checks
    /// referenced paths, and retains rounded image sequence durations for limits.
    ShotlistMeta1,
    /// Uses the reference diagnostics for extensions, media members, paths and
    /// image sequence duration.
    Reference,
}

/// One listed file of the package with its declared size and digest.
#[derive(Clone, Debug)]
pub struct InventoryFile {
    pub path: String,
    pub bytes: u64,
    pub sha256: [u8; 32],
}

/// The inventory of a manifest that passed the schema.
pub fn inventory(raw: &Value) -> Vec<InventoryFile> {
    use semantic::{array, string, uint};
    array(&raw["files"])
        .iter()
        .map(|value| {
            let digest = string(value, "sha256");
            let mut sha256 = [0; 32];
            for (i, byte) in sha256.iter_mut().enumerate() {
                *byte = u8::from_str_radix(&digest[i * 2..i * 2 + 2], 16).expect("schema SHA-256");
            }
            InventoryFile {
                path: string(value, "path").to_owned(),
                bytes: uint(value, "bytes"),
                sha256,
            }
        })
        .collect()
}
