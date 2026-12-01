use super::{types::Event, *};
use std::collections::BTreeSet;

pub(super) fn take<'a>(state: &'a State, id: &str) -> io::Result<&'a TakeRecord> {
    state
        .takes
        .iter()
        .find(|take| take.id == id)
        .ok_or_else(|| invalid("unknown take identity"))
}
fn take_mut<'a>(state: &'a mut State, id: &str) -> io::Result<&'a mut TakeRecord> {
    state
        .takes
        .iter_mut()
        .find(|take| take.id == id)
        .ok_or_else(|| invalid("unknown take identity"))
}
pub(super) fn identity(state: &State, prefix: &str) -> String {
    format!("{prefix}_{}_{:016x}", state.session_id, state.sequence + 1)
}

pub(super) fn publication(
    state: &State,
    inputs: Vec<ContentInput>,
    cancel: &AtomicBool,
) -> io::Result<PublicationPlan> {
    check(cancel)?;
    if state.pending.is_some() {
        return Err(invalid("unresolved publication blocks new publication"));
    }
    let eligible: BTreeSet<_> = state
        .takes
        .iter()
        .filter(|t| t.completed && t.kept)
        .map(|t| t.id.as_str())
        .collect();
    if inputs.is_empty() || inputs.len() != eligible.len() || inputs.len() > validate::MAX_TAKES {
        return Err(invalid(
            "publication must include exactly the completed kept takes",
        ));
    }
    let mut seen = BTreeSet::new();
    let mut items = Vec::with_capacity(inputs.len());
    for input in inputs {
        check(cancel)?;
        if !eligible.contains(input.take_id.as_str()) || !seen.insert(input.take_id.clone()) {
            return Err(invalid("invalid or duplicate publication take"));
        }
        let take = take(state, &input.take_id)?;
        validate::content(&input.content, cancel)?;
        let by_source = take
            .versions
            .iter()
            .find(|known| known.source_keys.contains(&input.source_key));
        let known = by_source.or_else(|| {
            take.versions
                .iter()
                .find(|known| known.content.content_hash == input.content.content_hash)
        });
        let version = if let Some(known) = known {
            if known.content != input.content {
                return Err(invalid(
                    "known take content must reuse its exact stored render and metadata",
                ));
            }
            known.version
        } else {
            if input.content.canvas != state.plan.canvas {
                return Err(invalid("new content must use the current admitted canvas"));
            }
            take.versions
                .iter()
                .map(|record| record.version)
                .max()
                .unwrap_or(0)
                .checked_add(1)
                .filter(|v| *v <= validate::MAX_SAFE)
                .ok_or_else(|| invalid("take version exhausted"))?
        };
        items.push(PublicationItem {
            input,
            version,
            shot_id: take.shot_id.clone(),
            shot_revision: take.shot_revision.clone(),
            number: take.number,
            recorded_at: take
                .recorded_at
                .clone()
                .ok_or_else(|| invalid("completed take has no start timestamp"))?,
            preferred: take.preferred,
        });
    }
    // Input order is retained: it is part of the exact outgoing review.
    Ok(PublicationPlan {
        sequence: state.sequence,
        based_on: BasedOn {
            package_id: state.plan.package_id.clone(),
            project_ref: state.plan.project_ref.clone(),
            revision: state.plan.revision.clone(),
        },
        items,
    })
}

pub(super) fn apply(state: &mut State, event: &Event, cancel: &AtomicBool) -> io::Result<()> {
    check(cancel)?;
    match event {
        Event::Reserved { take: reservation } => {
            if state.takes.len() >= validate::MAX_TAKES
                || !reservation.id.strip_prefix("take_").is_some_and(|s| {
                    s.len() == 32
                        && s.bytes()
                            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                })
                || state.takes.iter().any(|t| t.id == reservation.id)
                || reservation.completed
                || !reservation.kept
                || reservation.preferred
                || !reservation.versions.is_empty()
                || reservation.canvas != state.plan.canvas
            {
                return Err(invalid("invalid take reservation"));
            }
            let shot = state
                .plan
                .shots
                .iter()
                .find(|shot| shot.id == reservation.shot_id)
                .ok_or_else(|| invalid("reservation shot absent from plan"))?;
            if reservation.shot_revision != shot.revision {
                return Err(invalid("reservation shot revision changed"));
            }
            let next = state
                .takes
                .iter()
                .filter(|t| t.shot_id == reservation.shot_id)
                .map(|t| t.number)
                .max()
                .unwrap_or(0)
                + 1;
            if reservation.number != next || next > validate::MAX_SAFE {
                return Err(invalid("take number would be reused or exceeds bounds"));
            }
            if let Some(at) = &reservation.recorded_at {
                validate::timestamp(at)?;
            }
            state.takes.push(reservation.clone());
        }
        Event::Started {
            take_id,
            recorded_at,
        } => {
            validate::timestamp(recorded_at)?;
            let take = take_mut(state, take_id)?;
            if take.completed || take.recorded_at.is_some() {
                return Err(invalid("take start timestamp is immutable"));
            }
            take.recorded_at = Some(recorded_at.clone());
        }
        Event::Completed { take_id } => {
            let take = take_mut(state, take_id)?;
            if take.completed || take.recorded_at.is_none() {
                return Err(invalid("take completion requires one recorded start"));
            }
            take.completed = true;
        }
        Event::Kept { take_id, kept } => {
            let take = take_mut(state, take_id)?;
            if take.kept == *kept {
                return Err(invalid("redundant take keep event"));
            }
            take.kept = *kept;
            if !kept {
                take.preferred = false;
            }
        }
        Event::Preferred { take_id } => {
            let selected = take(state, take_id)?;
            if !selected.completed || !selected.kept || selected.preferred {
                return Err(invalid("preferred take must be completed and kept"));
            }
            let shot = selected.shot_id.clone();
            for take in &mut state.takes {
                if take.shot_id == shot {
                    take.preferred = take.id == *take_id;
                }
            }
        }
        Event::PlanUpdated { plan } => {
            validate::plan(plan, cancel)?;
            if plan.project_ref != state.plan.project_ref || plan.revision == state.plan.revision {
                return Err(invalid("different project or inconsistent plan revision"));
            }
            state.plan = plan.as_ref().clone();
        }
        Event::PreferenceCleared { shot_id } => {
            let selected = state
                .takes
                .iter_mut()
                .find(|take| take.shot_id == *shot_id && take.preferred)
                .ok_or_else(|| invalid("shot has no preferred take to clear"))?;
            selected.preferred = false;
        }
        Event::PublicationPending { pending } => {
            validate::publication_ids(&pending.plan)?;
            if !validate::token(&pending.id, false)
                || pending.id != identity(state, "pub")
                || !pending.destination.is_absolute()
                || pending.destination.file_name().is_none()
            {
                return Err(invalid("invalid publication identity or destination"));
            }
            let inputs = pending
                .plan
                .items
                .iter()
                .map(|item| item.input.clone())
                .collect();
            if publication(state, inputs, cancel)? != pending.plan {
                return Err(invalid("reviewed publication is stale"));
            }
            state.pending = Some(pending.clone());
        }
        Event::PublicationFinished { id, outcome } => {
            let pending = state
                .pending
                .as_ref()
                .filter(|p| p.id == *id)
                .cloned()
                .ok_or_else(|| invalid("publication is not pending"))?;
            let retain_versions = match outcome {
                PublicationOutcome::Published { bytes, .. } => {
                    if *bytes == 0 || *bytes > validate::MAX_SAFE {
                        return Err(invalid("invalid published archive byte count"));
                    }
                    true
                }
                PublicationOutcome::AssumedPublished { explanation } => {
                    validate::assumption_reason(explanation)?;
                    true
                }
                PublicationOutcome::NotPublished => false,
            };
            if retain_versions {
                for item in &pending.plan.items {
                    let take = take_mut(state, &item.input.take_id)?;
                    if let Some(known) = take
                        .versions
                        .iter_mut()
                        .find(|known| known.version == item.version)
                    {
                        if known.content != item.input.content {
                            return Err(invalid("published version identity conflicts"));
                        }
                        if !known.source_keys.contains(&item.input.source_key) {
                            known.source_keys.push(item.input.source_key);
                        }
                    } else {
                        let next = take
                            .versions
                            .iter()
                            .map(|known| known.version)
                            .max()
                            .unwrap_or(0)
                            + 1;
                        if item.version != next {
                            return Err(invalid("published versions are not contiguous"));
                        }
                        take.versions.push(VersionRecord {
                            version: item.version,
                            source_keys: vec![item.input.source_key],
                            content: item.input.content.clone(),
                        });
                    }
                }
            }
            state.publications.push(PublicationRecord {
                pending,
                outcome: outcome.clone(),
            });
            state.pending = None;
        }
    }
    state.sequence += 1;
    Ok(())
}
