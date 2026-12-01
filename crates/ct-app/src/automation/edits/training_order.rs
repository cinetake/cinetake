//! Saved training records move intact; only identities/indices/locks are evaluated.
use super::super::protocol::{TrainingSide, U64};
use ct_model::{EditError, Project};
use std::collections::HashSet;

#[derive(Clone, Copy)]
enum Item {
    Question(usize),
    Hotspot(usize),
}
fn relocate<T>(
    items: &mut Vec<T>,
    from: usize,
    anchor: usize,
    side: TrainingSide,
) -> ct_model::EditResult<()> {
    let anchor_after = anchor - usize::from(from < anchor);
    let to = match side {
        TrainingSide::Before => anchor_after,
        TrainingSide::After => anchor_after.checked_add(1).ok_or(EditError::InvalidTime)?,
    };
    if from == to {
        return Ok(());
    }
    let record = items.remove(from);
    items.insert(to, record);
    Ok(())
}
pub(super) fn move_relative(
    project: &mut Project,
    item: U64,
    anchor: U64,
    side: TrainingSide,
) -> ct_model::EditResult<()> {
    if project.timeline.tracks.iter().any(|track| track.locked) {
        return Err(EditError::Locked);
    }
    if item.0 == 0 || anchor.0 == 0 || item == anchor {
        return Err(EditError::InvalidTime);
    }
    let mut seen = HashSet::new();
    let (mut source, mut target) = (None, None);
    for (index, question) in project.training.questions.iter().enumerate() {
        if question.id == 0 || !seen.insert(question.id) {
            return Err(ambiguous());
        }
        if question.id == item.0 {
            source = Some(Item::Question(index));
        }
        if question.id == anchor.0 {
            target = Some(Item::Question(index));
        }
    }
    for (index, hotspot) in project.training.hotspots.iter().enumerate() {
        if hotspot.id == 0 || !seen.insert(hotspot.id) {
            return Err(ambiguous());
        }
        if hotspot.id == item.0 {
            source = Some(Item::Hotspot(index));
        }
        if hotspot.id == anchor.0 {
            target = Some(Item::Hotspot(index));
        }
    }
    // All checks precede the single remove/insert, even for an already adjacent item.
    match (
        source.ok_or(EditError::NotFound)?,
        target.ok_or(EditError::NotFound)?,
    ) {
        (Item::Question(from), Item::Question(anchor)) => {
            relocate(&mut project.training.questions, from, anchor, side)
        }
        (Item::Hotspot(from), Item::Hotspot(anchor)) => {
            relocate(&mut project.training.hotspots, from, anchor, side)
        }
        _ => Err(EditError::UnsupportedGroup(
            "training items can move only within their saved question or hotspot list".into(),
        )),
    }
}
fn ambiguous() -> EditError {
    EditError::UnsupportedGroup(
        "training identities must be positive and globally unambiguous".into(),
    )
}

#[cfg(test)]
#[path = "training_order/tests.rs"]
mod tests;
