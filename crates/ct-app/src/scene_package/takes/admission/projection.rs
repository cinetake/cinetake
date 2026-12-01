use super::*;

/// Build/cache this projection on the owned worker after admission. This is not
/// intended to serialize/revalidate the whole plan on every paint frame.
pub(in crate::scene_package) fn guide_view(
    plan: &session::Plan,
    selected: Option<&str>,
) -> io::Result<panel::GuideView> {
    validate_plan(plan)?;
    let mut known = metadata(&plan.raw)?;
    let scenes: BTreeMap<_, _> = known
        .scenes
        .into_iter()
        .map(|scene| {
            let label = scene.title.unwrap_or_else(|| scene.id.clone());
            (scene.id, label)
        })
        .collect();
    known.shots.sort_by_key(|shot| shot.order);
    let selected_shot = selected
        .filter(|id| known.shots.iter().any(|shot| shot.id == *id))
        .map(str::to_owned)
        .or_else(|| known.shots.first().map(|shot| shot.id.clone()));
    let shots = known
        .shots
        .into_iter()
        .map(|shot| panel::ShotView {
            id: shot.id,
            revision: shot.revision,
            title: shot.title,
            scene: shot
                .scene_id
                .as_ref()
                .and_then(|id| scenes.get(id))
                .cloned(),
            instruction: shot.instruction,
            narration: shot.narration_text,
            target_flicks: shot.target_duration,
        })
        .collect();
    Ok(panel::GuideView {
        package_id: plan.package_id.clone(),
        project_ref: plan.project_ref.clone(),
        revision: plan.revision.clone(),
        format: format(&plan.canvas),
        shots,
        selected_shot,
    })
}

/// Passive ledger facts only. The controller must apply its actual recording,
/// finalizer, job and editor ownership before permitting any returned action.
/// Incomplete reservations require recovery unless a live owner accounts for
/// them; this function never infers that a native worker is still finalizing.
pub(in crate::scene_package) fn session_view(session: &session::Session) -> panel::SessionView {
    let state = session.snapshot();

    let takes = state
        .takes
        .iter()
        .map(|take| {
            let binding = match session
                .binding_status(&take.id)
                .expect("take is in this snapshot")
            {
                session::BindingStatus::Removed => panel::BindingState::Removed,
                session::BindingStatus::Revised => panel::BindingState::Revised,
                session::BindingStatus::Current => panel::BindingState::Current,
            };
            let completed = take.completed && take.recorded_at.is_some();
            let take_state = if !take.kept {
                panel::TakeState::Discarded
            } else if completed {
                panel::TakeState::Kept
            } else {
                panel::TakeState::RecoveryRequired
            };
            panel::TakeView {
                id: take.id.clone(),
                shot_id: take.shot_id.clone(),
                shot_revision: take.shot_revision.clone(),
                number: take.number,
                recorded_at: take.recorded_at.clone(),
                format: format(&take.canvas),
                state: take_state,
                binding,
                preferred: take.preferred,
                can_open: completed,
                can_change_state: true,
                can_rerender: completed && take.kept && state.pending.is_none(),
                can_recover: !completed
                    && take.recorded_at.is_some()
                    && take.kept
                    && state.pending.is_none(),
                can_confirm_recovery: false,
            }
        })
        .collect();
    panel::SessionView {
        id: state.session_id.clone(),
        folder: session.root().to_path_buf(),
        takes,
    }
}

fn format(canvas: &session::Canvas) -> panel::Format {
    panel::Format {
        width: canvas.width,
        height: canvas.height,
        fps_num: canvas.frame_num,
        fps_den: canvas.frame_den,
        sample_rate: canvas.sample_rate,
    }
}
