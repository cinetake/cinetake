//! Dry-run and fresh transactional application of reviewed offsets.
use std::collections::HashSet;
use std::sync::Arc;

use ct_model::{ClipId, EditError, Project, Time, Timeline};

use super::identity::{Error, SelectionOwner, Stamp};
use crate::{EditorApp, scoped_editor::ScopedEditor};

#[derive(Debug)]
pub(super) struct Plan {
    pub original: Arc<Project>,
    pub draft: Arc<Project>,
    pub root_after: Arc<Project>,
    pub deltas: Vec<Time>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ApplyOutcome {
    Unchanged,
    Changed,
}

fn shifted(start: Time, duration: Time, delta: Time) -> Result<Time, Error> {
    let start = i128::from(start.ticks()) + i128::from(delta.ticks());
    let end = start + i128::from(duration.ticks());
    if start < 0 || duration <= Time::ZERO {
        return Err(Error::Clock);
    }
    i64::try_from(end).map_err(|_| Error::Clock)?;
    Ok(Time(i64::try_from(start).map_err(|_| Error::Clock)?))
}

fn move_exact(
    timeline: &mut Timeline,
    original: &Timeline,
    ids: &[ClipId],
    delta: Time,
) -> Result<(), Error> {
    if timeline != original {
        return Err(Error::Stale);
    }
    let moving: HashSet<_> = ids.iter().copied().collect();
    let expanded: HashSet<_> = timeline.edit_group_ids(ids).into_iter().collect();
    if expanded != moving {
        return Err(Error::Relationships);
    }
    let mut expected = original.clone();
    // All unchecked Time additions in the existing movement path are preceded
    // by this wide validation, including every coupled member's new end.
    for id in ids {
        let at = timeline.find(*id).ok_or(Error::Relationships)?;
        let track = &timeline.tracks[at.track];
        if track.locked {
            return Err(Error::Locked);
        }
        if track.magnetic {
            return Err(Error::Magnetic);
        }
        let clip = &track.clips[at.index];
        expected.tracks[at.track].clips[at.index].start =
            shifted(clip.start, clip.duration, delta)?;
    }
    for track in &mut expected.tracks {
        track.clips.sort_by_key(|clip| clip.start);
    }
    timeline.move_clips(ids, delta, 0)?;
    // The canonical move owns caption follow/split/fades/IDs. Every other field,
    // including transitions and relationship membership, must match literally.
    expected.captions = timeline.captions.clone();
    if *timeline != expected {
        return Err(Error::Nonliteral);
    }
    Ok(())
}

fn delta(
    reference: &super::identity::Source,
    target: &super::identity::Source,
    reference_origin: Time,
    target_origin: Time,
    lag_samples: i64,
) -> Result<Time, Error> {
    if !reference.crop.contains(&reference_origin) || !target.crop.contains(&target_origin) {
        return Err(Error::Clock);
    }
    let reference = &reference.clip;
    let target = &target.clip;
    let start = i128::from(reference.start.ticks())
        + (i128::from(reference_origin.ticks()) - i128::from(reference.source_in.ticks()))
        - (i128::from(target_origin.ticks()) - i128::from(target.source_in.ticks()))
        - i128::from(lag_samples) * 44_100;
    if start < 0 {
        return Err(Error::Clock);
    }
    i64::try_from(start).map_err(|_| Error::Clock)?;
    Ok(Time(
        i64::try_from(start - i128::from(target.start.ticks())).map_err(|_| Error::Clock)?,
    ))
}

fn move_targets(timeline: &mut Timeline, stamp: &Stamp, deltas: &[Time]) -> Result<(), Error> {
    if timeline != &stamp.original.timeline || deltas.len() != stamp.target_groups.len() {
        return Err(Error::Stale);
    }
    if let [delta] = deltas {
        return move_exact(
            timeline,
            &stamp.original.timeline,
            &stamp.target_groups[0],
            *delta,
        );
    }
    let moves: Vec<_> = stamp
        .target_groups
        .iter()
        .zip(deltas)
        .flat_map(|(ids, delta)| ids.iter().map(move |id| (*id, *delta)))
        .collect();
    timeline.move_clips_with_deltas(&moves)?;
    Ok(())
}

impl Plan {
    #[cfg(test)]
    pub fn prepare(
        stamp: &Stamp,
        reference_origin: Time,
        target_origin: Time,
        lag_samples: i64,
    ) -> Result<Self, Error> {
        Self::prepare_clocks(stamp, [(reference_origin, target_origin, lag_samples)])
    }

    pub fn prepare_reports(
        stamp: &Stamp,
        reports: &[super::worker::Report],
    ) -> Result<Self, Error> {
        Self::prepare_clocks(
            stamp,
            reports
                .iter()
                .map(|r| (r.reference_origin, r.target_origin, r.estimate.lag_samples)),
        )
    }

    fn prepare_clocks(
        stamp: &Stamp,
        clocks: impl IntoIterator<Item = (Time, Time, i64), IntoIter: ExactSizeIterator>,
    ) -> Result<Self, Error> {
        let clocks = clocks.into_iter();
        if clocks.len() != stamp.targets.len() {
            return Err(Error::Relationships);
        }
        let deltas = stamp
            .targets
            .iter()
            .zip(clocks)
            .map(|(target, (reference_origin, target_origin, lag))| {
                delta(
                    &stamp.reference,
                    target,
                    reference_origin,
                    target_origin,
                    lag,
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        if deltas.iter().all(|delta| *delta == Time::ZERO) {
            return Ok(Self {
                original: Arc::clone(&stamp.original),
                draft: Arc::clone(&stamp.original),
                root_after: Arc::clone(&stamp.root),
                deltas,
            });
        }
        let mut scratch = ScopedEditor::new(stamp.root.as_ref().clone());
        if !stamp.scope.is_empty() && !scratch.focus(stamp.scope.clone()) {
            return Err(Error::Stale);
        }
        let mut rejection = None;
        scratch
            .apply_edit("Alignment dry run", |project| {
                move_targets(&mut project.timeline, stamp, &deltas).map_err(|error| {
                    rejection = Some(error);
                    EditError::Nothing
                })
            })
            .map_err(|error| rejection.unwrap_or(Error::Edit(error)))?;
        if stamp
            .reference_ids()
            .iter()
            .any(|id| scratch.project().timeline.clip(*id) != stamp.original.timeline.clip(*id))
        {
            return Err(Error::Nonliteral);
        }
        Ok(Self {
            original: Arc::clone(&stamp.original),
            draft: Arc::new(scratch.project().clone()),
            root_after: Arc::new(scratch.root_project().clone()),
            deltas,
        })
    }
}

pub(super) fn apply(
    app: &mut EditorApp,
    stamp: &Stamp,
    plan: &Plan,
    label: &str,
    current_owner: impl Fn(&EditorApp) -> SelectionOwner,
) -> Result<ApplyOutcome, Error> {
    if !stamp.current(app, &current_owner(app))
        || plan.original.as_ref() != stamp.original.as_ref()
        || plan.deltas.len() != stamp.target_groups.len()
    {
        return Err(Error::Stale);
    }
    if plan.deltas.iter().all(|delta| *delta == Time::ZERO) {
        if plan.draft.as_ref() != stamp.original.as_ref()
            || plan.root_after.as_ref() != stamp.root.as_ref()
        {
            return Err(Error::Nonliteral);
        }
        return Ok(ApplyOutcome::Unchanged);
    }
    app.finish_live_edit();
    if !stamp.current(app, &current_owner(app)) {
        return Err(Error::Stale);
    }
    let mut rejection = None;
    app.doc
        .editor
        .apply_root_edit(label, |project| {
            if project != stamp.root.as_ref() {
                rejection = Some(Error::Stale);
                return Err(EditError::Nothing);
            }
            let Some(timeline) = project.timeline.at_path_mut(&stamp.scope) else {
                rejection = Some(Error::Stale);
                return Err(EditError::Nothing);
            };
            move_targets(timeline, stamp, &plan.deltas).map_err(|error| {
                rejection = Some(error);
                EditError::Nothing
            })?;
            if !stamp.scope.is_empty() {
                project.timeline.refresh_group_lengths();
            }
            if project != plan.root_after.as_ref() {
                rejection = Some(Error::Nonliteral);
                return Err(EditError::Nothing);
            }
            Ok(())
        })
        .map_err(|error| rejection.unwrap_or(Error::Edit(error)))?;
    // The same group-length refresh used by scoped edits ran before the complete
    // root comparison inside the transaction. No cached Project was assigned.
    crate::transcription_review::source_changed(app);
    Ok(ApplyOutcome::Changed)
}
