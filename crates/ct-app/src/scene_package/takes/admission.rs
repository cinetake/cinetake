//! B3 admission bridge for durable plans and passive B4 projections.
//!
//! Reopening validates metadata again, not the old package's archive or media.
//! Session adoption and opaque revision updates remain explicit controller actions.
use super::{panel, session};
use crate::scene_package::shotlist::{self, Snapshot};
use serde::Deserialize;
use serde_json::Value;
use std::{collections::BTreeMap, io};

mod projection;
#[cfg(test)]
mod tests;
pub(in crate::scene_package) use projection::{guide_view, session_view};

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// Recheck the claimed snapshot key rather than treating the DTO as authority.
pub(in crate::scene_package) fn plan_from_snapshot(
    snapshot: &Snapshot,
) -> io::Result<session::Plan> {
    let checked = shotlist::validate_snapshot(&snapshot.raw)?;
    if checked.content_key != snapshot.content_key {
        return Err(invalid("shotlist snapshot content identity changed"));
    }
    from_admitted(&checked)
}

/// Run on the owned worker before restoring any guide or enabling session actions.
/// Raw foreign text is retained. Numeric clocks and opaque identities are exact.
pub(in crate::scene_package) fn validate_plan(plan: &session::Plan) -> io::Result<Snapshot> {
    let snapshot = shotlist::validate_snapshot(&plan.raw)?;
    let checked = from_admitted(&snapshot)?;
    if checked.package_id != plan.package_id
        || checked.project_ref != plan.project_ref
        || checked.revision != plan.revision
        || checked.canvas != plan.canvas
        || checked.content_key != plan.content_key
        || bindings(&checked.shots)? != bindings(&plan.shots)?
    {
        return Err(invalid(
            "stored session plan disagrees with its admitted raw metadata",
        ));
    }
    Ok(snapshot)
}

fn bindings(shots: &[session::PlannedShot]) -> io::Result<BTreeMap<&str, &str>> {
    let map: BTreeMap<_, _> = shots
        .iter()
        .map(|shot| (shot.id.as_str(), shot.revision.as_str()))
        .collect();
    if map.len() != shots.len() {
        return Err(invalid("duplicate stored shot identity"));
    }
    Ok(map)
}

fn from_admitted(snapshot: &Snapshot) -> io::Result<session::Plan> {
    let known = metadata(&snapshot.raw)?;
    Ok(session::Plan {
        package_id: known.id,
        project_ref: known.origin.project_ref,
        revision: known.origin.revision,
        content_key: snapshot.content_key,
        canvas: known.canvas.into(),
        shots: known
            .shots
            .into_iter()
            .map(|shot| session::PlannedShot {
                id: shot.id,
                revision: shot.revision,
            })
            .collect(),
        raw: snapshot.raw.clone(),
    })
}

// These are known-field projections after the real B3 parser. Unknown newer-minor
// fields remain in Plan.raw and are deliberately not interpreted on this route.
#[derive(Deserialize)]
struct Metadata {
    id: String,
    origin: Origin,
    canvas: Canvas,
    #[serde(default)]
    scenes: Vec<Scene>,
    shots: Vec<Shot>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Origin {
    project_ref: String,
    revision: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Canvas {
    width: u32,
    height: u32,
    frame_rate: Rate,
    sample_rate: u32,
}
#[derive(Deserialize)]
struct Rate {
    num: u32,
    den: u32,
}
#[derive(Deserialize)]
struct Scene {
    id: String,
    title: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Shot {
    id: String,
    revision: String,
    order: u64,
    title: String,
    instruction: String,
    scene_id: Option<String>,
    narration_text: Option<String>,
    target_duration: Option<u64>,
}
fn metadata(raw: &Value) -> io::Result<Metadata> {
    Metadata::deserialize(raw).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}
impl From<Canvas> for session::Canvas {
    fn from(value: Canvas) -> Self {
        Self {
            width: value.width,
            height: value.height,
            frame_num: value.frame_rate.num,
            frame_den: value.frame_rate.den,
            sample_rate: value.sample_rate,
        }
    }
}
