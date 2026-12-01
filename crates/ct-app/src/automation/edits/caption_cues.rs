//! Transaction-local caption identities and exact explicit insertion bounds.
use super::*;
use ct_model::captions::{CaptionId, CaptionTrack};
use std::collections::HashSet;

pub(super) struct Lifetime {
    reserved: HashSet<CaptionId>,
    live: HashSet<CaptionId>,
}
impl Lifetime {
    pub(super) fn new(lane: &CaptionTrack) -> Self {
        let live: HashSet<_> = lane.cues.iter().map(|cue| cue.id).collect();
        Self {
            reserved: live.clone(),
            live,
        }
    }
    pub(super) fn add(
        &mut self,
        lane: &mut CaptionTrack,
        start: super::super::protocol::I64,
        end: super::super::protocol::I64,
        text: &str,
    ) -> ct_model::EditResult<CaptionId> {
        if !super::super::protocol::valid_caption_interval(start.0, end.0) {
            return Err(EditError::InvalidTime);
        }
        Ok(lane.add_with_reserved(
            Time(start.0),
            Time(end.0),
            text.to_owned(),
            &mut self.reserved,
        ))
    }
    pub(super) fn observe(
        &mut self,
        lane: &CaptionTrack,
        admitted: Option<CaptionId>,
    ) -> ct_model::EditResult<()> {
        let next: HashSet<_> = lane.cues.iter().map(|cue| cue.id).collect();
        if next
            .difference(&self.live)
            .any(|id| Some(*id) != admitted && self.reserved.contains(id))
        {
            return Err(EditError::UnsupportedGroup(
                "caption-editing batch would reuse a removed caption identity".into(),
            ));
        }
        self.reserved.extend(next.iter().copied());
        self.live = next;
        Ok(())
    }
}

pub(super) fn remove(lane: &mut CaptionTrack, id: CaptionId) -> ct_model::EditResult<()> {
    if lane.cue(id).is_none() {
        return Err(EditError::NotFound);
    }
    // This is the existing caption UI deletion operation; no model remove API.
    lane.cues.retain(|cue| cue.id != id);
    Ok(())
}

pub(super) fn update_timing(
    lane: &mut CaptionTrack,
    id: CaptionId,
    start: super::super::protocol::I64,
    end: super::super::protocol::I64,
) -> ct_model::EditResult<()> {
    if !super::super::protocol::valid_caption_interval(start.0, end.0) {
        return Err(EditError::InvalidTime);
    }
    let cue = lane.cue_mut(id).ok_or(EditError::NotFound)?;
    let times = (Time(start.0), Time(end.0));
    if (cue.start, cue.end) != times {
        // This operation edits only the explicit accepted interval. Authored
        // cue-local curves and import metadata stay exactly as the user kept them.
        (cue.start, cue.end) = times;
        lane.sort();
    }
    Ok(())
}
