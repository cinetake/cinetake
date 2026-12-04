use super::*;

pub(super) fn sync(app: &mut EditorApp) {
    let sequence = app.takes.state().map(|s| s.sequence);
    if app.takes.sequence != sequence || app.takes.view.session.is_none() {
        if let Some(session) = &app.takes.session {
            app.takes.view.session = Some(admission::session_view(session));
            match admission::guide_view(
                &session.snapshot().plan,
                app.takes.selected_shot.as_deref(),
            ) {
                Ok(guide) => app.takes.view.guide = Some(guide),
                Err(e) => app.takes.status = Some(e.to_string()),
            }
        } else if app.takes.state().is_none() {
            app.takes.view.session = None;
            app.takes.view.guide = None;
        }
        app.takes.sequence = sequence;
    }
    let idle = idle(app) && !app.takes.is_busy();
    let has_session = app.takes.session.is_some();
    let unresolved = app.takes.state().is_some_and(|s| s.pending.is_some());
    app.takes.view.permissions = panel::Permissions {
        create_session: idle
            && !unresolved
            && crate::scene_package::shotlist::snapshot_available(app),
        open_session: idle && !unresolved,
        select: idle,
        new_workspace: idle && has_session && !app.doc.is_dirty(),
        record_setup: idle && recording_defaults(app).is_ok_and(|d| d.is_some()),
        update_guide: idle
            && has_session
            && crate::scene_package::shotlist::snapshot_available(app),
        prepare: idle && has_session && !unresolved,
        review: idle && app.takes.ready.is_some(),
    };
    app.takes.view.selected_take = app.takes.selected_take.clone();
    app.takes.view.status = app.takes.status.clone();
    app.takes.view.workspace = app
        .takes
        .workspace
        .as_ref()
        .and_then(|working| {
            app.takes
                .state()?
                .takes
                .iter()
                .find(|t| t.id == working.take_id)
        })
        .map(|take| panel::WorkspaceView {
            shot_id: take.shot_id.clone(),
            shot_revision: take.shot_revision.clone(),
            format: format(&take.canvas),
        });
    let recoverable = app
        .takes
        .state()
        .map(|s| {
            s.takes
                .iter()
                .filter(|t| {
                    t.kept && !t.completed && t.recorded_at.is_some() && s.pending.is_none()
                })
                .map(|t| t.id.clone())
                .collect::<std::collections::BTreeSet<_>>()
        })
        .unwrap_or_default();
    let owned_workspace = app
        .takes
        .workspace
        .as_ref()
        .filter(|w| w.owns(app))
        .map(|w| w.take_id.clone());
    if let Some(session) = &mut app.takes.view.session {
        for take in &mut session.takes {
            if app.takes.native.is_some()
                && app
                    .takes
                    .workspace
                    .as_ref()
                    .is_some_and(|w| w.take_id == take.id)
            {
                take.state = panel::TakeState::Finalizing;
            }
            take.can_recover = recoverable.contains(&take.id)
                && idle
                && !app.doc.is_dirty()
                && app.takes.native.is_none();
            take.can_confirm_recovery = idle
                && !app.doc.is_dirty()
                && app
                    .takes
                    .recovered
                    .as_ref()
                    .is_some_and(|r| r.take_id() == take.id)
                && owned_workspace.as_deref() == Some(take.id.as_str());
            take.can_open = idle;
            take.can_change_state = idle;
            take.can_rerender = idle
                && app
                    .takes
                    .workspace
                    .as_ref()
                    .is_some_and(|w| w.take_id == take.id);
        }
    }
    app.takes.view.modal = if let Some(worker) = &app.takes.worker {
        panel::ModalView::Busy {
            stage: if worker.cancel.load(Ordering::Acquire) {
                panel::JobStage::Retiring
            } else {
                worker.stage
            },
            progress: app
                .takes
                .progress
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
            cancellable: true,
        }
    } else if app.takes.reviewing {
        app.takes
            .ready
            .as_ref()
            .map_or(panel::ModalView::None, |batch| {
                panel::ModalView::Review(review(app, batch))
            })
    } else {
        panel::ModalView::None
    };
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
fn review(app: &EditorApp, batch: &jobs::Batch) -> panel::OutgoingReview {
    let takes = batch
        .package
        .summaries()
        .iter()
        .filter_map(|summary| {
            let take = app
                .takes
                .view
                .session
                .as_ref()?
                .takes
                .iter()
                .find(|t| t.id == summary.assignment.id)?
                .clone();
            let row = batch
                .rows
                .iter()
                .find(|r| r.take_id == summary.assignment.id)?;
            let mut take = take;
            take.format = panel::Format {
                width: summary.metadata.width,
                height: summary.metadata.height,
                fps_num: summary.metadata.frame_rate.num,
                fps_den: summary.metadata.frame_rate.den,
                sample_rate: summary.metadata.audio_streams.first()?.sample_rate,
            };
            let mut files = vec![panel::InventoryFile {
                path: summary.media_path.clone(),
                bytes: summary.media.bytes,
                sha256: hex(summary.media.sha256),
            }];
            if let Some(path) = &summary.license_path
                && let Some(file) = batch.inventory.iter().find(|file| file.path == *path)
            {
                files.push(file.clone());
            }
            if let Some(file) = batch
                .inventory
                .iter()
                .find(|file| file.path == "manifest.json")
            {
                files.push(file.clone());
            }
            Some(panel::OutgoingTake {
                synthetic_reasons: row.evaluated.presentation.synthetic_reasons.clone(),
                take,
                version: summary.assignment.version,
                duration_flicks: summary.metadata.duration,
                bytes: summary.media.bytes,
                sha256: hex(summary.media.sha256),
                content_hash: hex(summary.content_hash),
                reuse: if row.evaluated.reused {
                    panel::Reuse::Stored
                } else {
                    panel::Reuse::NewlyRendered
                },
                files,
                can_preview: true,
            })
        })
        .collect();
    let declaration_error = jobs::check_declarations(&app.takes.form)
        .err()
        .map(|problem| ct_i18n::tr(problem.message_key()));
    panel::OutgoingReview {
        id: batch.plan.sequence,
        based_on_package: batch.plan.based_on.package_id.clone(),
        project_ref: batch.plan.based_on.project_ref.clone(),
        revision: batch.plan.based_on.revision.clone(),
        takes,
        can_confirm: declaration_error.is_none()
            && !app.takes.dirty_declarations
            && app.takes.stamp.as_ref().is_some_and(|s| s.current(app)),
        warning: Some(ct_i18n::tr("take-session-mixed-formats")),
        declaration_error,
    }
}
fn hex(bytes: [u8; 32]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
