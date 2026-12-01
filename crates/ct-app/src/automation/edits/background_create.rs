//! One exact default Background on one existing nonmagnetic root track.
use super::super::protocol::{BackgroundCreateKind, valid_background_create_interval};
use ct_model::{Background, Clip, ClipId, ClipSource, EditError, Project, Time, TrackId};

pub(super) fn insert(
    project: &mut Project,
    track: TrackId,
    start: i64,
    duration: i64,
    kind: BackgroundCreateKind,
) -> ct_model::EditResult<ClipId> {
    if !valid_background_create_interval(start, duration) {
        return Err(EditError::InvalidTime);
    }
    if track.0 == 0 {
        return Err(EditError::NotFound);
    }
    let mut found = project
        .timeline
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, row)| row.id == track);
    let (index, row) = found.next().ok_or(EditError::NotFound)?;
    if found.next().is_some() {
        return Err(EditError::UnsupportedGroup(
            "background target track identity is ambiguous".into(),
        ));
    }
    if row.locked {
        return Err(EditError::Locked);
    }
    if row.magnetic {
        return Err(EditError::UnsupportedGroup(
            "background creation requires a nonmagnetic track".into(),
        ));
    }
    project
        .timeline
        .validate()
        .map_err(|_| EditError::InvalidTime)?;
    // Wide interval admission ran before construction and all old ends are now
    // validated before is_free/insertion's normal end/normalization operations.
    let end = super::checked(i128::from(start) + i128::from(duration))?;
    if !row.is_free(Time(start), end, &[]) {
        return Err(EditError::Overlap);
    }
    let incoming = Clip::new(
        Time(start),
        Time(duration),
        ClipSource::Background(Background::new(kind.into())),
        Time::ZERO,
        None,
    );
    let mut candidate = project.timeline.clone();
    let id = candidate.insert_clip(index, incoming.clone())?;
    if id.0 == 0 || project.timeline.find(id).is_some() {
        return Err(EditError::InvalidTime);
    }
    let mut expected = project.timeline.tracks.clone();
    let mut accepted = incoming;
    accepted.id = id;
    expected[index].clips.push(accepted);
    expected[index].clips.sort_by_key(|clip| clip.start);
    if candidate.tracks != expected
        || candidate.captions != project.timeline.captions
        || candidate.markers != project.timeline.markers
        || candidate.camera != project.timeline.camera
    {
        return Err(EditError::UnsupportedGroup(
            "background insertion would change existing content".into(),
        ));
    }
    candidate.validate().map_err(|_| EditError::InvalidTime)?;
    project.timeline = candidate;
    Ok(id)
}

#[cfg(test)]
#[path = "background_create/tests.rs"]
mod tests;
