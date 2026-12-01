//! Immutable handoff of admitted guide metadata to the separately owned B4
//! session. This does not adopt media or turn persisted metadata into a new
//! archive-admission claim.
use super::{guide::Guide, manifest};
use crate::EditorApp;
use serde_json::Value;
use std::{io, sync::Arc};

#[derive(Clone)]
pub(in crate::scene_package) struct Snapshot {
    pub raw: Value,
    pub content_key: [u8; 32],
}
pub(in crate::scene_package) fn selected_snapshot(app: &EditorApp) -> Option<Snapshot> {
    let active = app.shotlist.active()?;
    Some(Snapshot {
        raw: active.guide.manifest().raw.clone(),
        content_key: active.guide.content_key(),
    })
}
pub(in crate::scene_package) fn snapshot_available(app: &EditorApp) -> bool {
    app.shotlist.active().is_some()
}
pub(in crate::scene_package) fn validate_snapshot(raw: &Value) -> io::Result<Snapshot> {
    let bytes = serde_json::to_vec(raw).map_err(io::Error::other)?;
    let manifest = manifest::validate(&bytes)
        .map_err(|report| io::Error::new(io::ErrorKind::InvalidData, format!("{report:?}")))?;
    let guide = Guide::new(Arc::new(manifest));
    Ok(Snapshot {
        raw: guide.manifest().raw.clone(),
        content_key: guide.content_key(),
    })
}

pub(in crate::scene_package) fn validate_update(
    previous: &Snapshot,
    candidate: &Snapshot,
) -> io::Result<()> {
    let old = manifest::validate(&serde_json::to_vec(&previous.raw).map_err(io::Error::other)?)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{e:?}")))?;
    let new = manifest::validate(&serde_json::to_vec(&candidate.raw).map_err(io::Error::other)?)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{e:?}")))?;
    match Guide::new(Arc::new(old)).decision(&new) {
        super::guide::UpdateDecision::NoOp | super::guide::UpdateDecision::Update(_) => Ok(()),
        refusal => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("Guide update refused: {refusal:?}"),
        )),
    }
}

#[cfg(all(test, windows))]
pub(in crate::scene_package) fn choose_package_for_test(
    app: &mut EditorApp,
    path: std::path::PathBuf,
) {
    super::controller::select_path(app, path);
}
