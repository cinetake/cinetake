//! Change only one exact existing behavior row's numeric Properties parameters.
use super::super::protocol::{Edit, EditResult, valid_behavior_parameters};
use ct_model::{ClipId, EditError, Time, Timeline};

pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    index: u64,
    amount_ppm: u64,
    cycles_ppm: u64,
) -> ct_model::EditResult<()> {
    if !valid_behavior_parameters(amount_ppm, cycles_ppm) {
        return Err(EditError::InvalidTime);
    }
    if id.0 == 0 {
        return Err(EditError::NotFound);
    }
    let mut matching = timeline.tracks.iter().enumerate().flat_map(|(track, row)| {
        row.clips
            .iter()
            .enumerate()
            .filter_map(move |(index, clip)| (clip.id == id).then_some((track, index)))
    });
    let (track, at) = matching.next().ok_or(EditError::NotFound)?;
    if matching.next().is_some() {
        return Err(EditError::UnsupportedGroup(
            "behavior parameter clip identity is ambiguous".into(),
        ));
    }
    let row = &mut timeline.tracks[track];
    if row.locked {
        return Err(EditError::Locked);
    }
    let clip = &mut row.clips[at];
    if !clip.source.has_video() || clip.duration <= Time::ZERO {
        return Err(EditError::UnsupportedGroup(
            "behavior parameters require an unlocked picture with positive duration".into(),
        ));
    }
    let index = usize::try_from(index).map_err(|_| EditError::NotFound)?;
    let behavior = clip
        .transform
        .behaviors
        .get_mut(index)
        .ok_or(EditError::NotFound)?;
    // These fields are independent of timed-layout ownership. Never regenerate,
    // validate or sample the row's progress, kind, phase or neighboring rows.
    let amount = amount_ppm as f32 / 1_000_000.0;
    let cycles = cycles_ppm as f32 / 1_000_000.0;
    // Numeric equality deliberately retains saved negative-zero amount bits.
    if behavior.amount != amount {
        behavior.amount = amount;
    }
    if behavior.cycles != cycles {
        behavior.cycles = cycles;
    }
    Ok(())
}

pub(super) fn apply(timeline: &mut Timeline, edit: &Edit) -> ct_model::EditResult<EditResult> {
    let Edit::SetClipBehaviorParameters {
        clip,
        index,
        behavior_amount_ppm,
        behavior_cycles_ppm,
    } = edit
    else {
        unreachable!("behavior parameter edit");
    };
    set(
        timeline,
        ClipId(clip.0),
        index.0,
        behavior_amount_ppm.0,
        behavior_cycles_ppm.0,
    )?;
    Ok(EditResult::SetClipBehaviorParameters {
        clip: *clip,
        index: *index,
    })
}

#[cfg(test)]
#[path = "behavior_parameters/tests.rs"]
mod tests;
