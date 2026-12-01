//! Additional owned-project constraints; no physical output or production mutation.
use super::super::{
    identity::{Error, Stamp},
    movement::{self, Plan},
};
use super::*;
use ct_model::{EditLinkId, SyncGroupId};
use std::io::Write;

fn capture(app: &EditorApp, roles: identity::Roles) -> Stamp {
    Stamp::capture(app, roles, &app.alignment_review.selection_owner).unwrap()
}

/// Target --edit--> A --saved-sync--> B --edit--> C. All clocks start at2s;
/// the reference remains independent and is never part of this closure.
fn chain(app: &mut EditorApp, roles: identity::Roles) -> [ClipId; 4] {
    app.edit("Generated transitive alignment partners", |project| {
        let template = project.timeline.clip(roles.target).unwrap().clone();
        let mut ids = [roles.target; 4];
        for (slot, index) in [(1, 2), (2, 3), (3, 4)] {
            project.timeline.add_track(index);
            project.timeline.tracks[index].magnetic = false;
            ids[slot] = project.timeline.insert_clip(index, template.clone())?;
        }
        for (id, link) in [
            (ids[0], EditLinkId(1000)),
            (ids[1], EditLinkId(1000)),
            (ids[2], EditLinkId(1001)),
            (ids[3], EditLinkId(1001)),
        ] {
            let at = project.timeline.find(id).unwrap();
            project.timeline.tracks[at.track].clips[at.index].edit_link = Some(link);
        }
        for id in [ids[1], ids[2]] {
            let at = project.timeline.find(id).unwrap();
            project.timeline.tracks[at.track].clips[at.index].sync_group = Some(SyncGroupId(1002));
        }
        Ok(ids)
    })
    .unwrap()
}

#[test]
fn unlocked_transitive_partners_move_literally_with_reference_and_history_preserved() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new(4800);
    let (_, mut app, roles) = fixture.app([1000, 2000]);
    let ids = chain(&mut app, roles);
    let before = Snapshot::of(&app);
    let stamp = capture(&app, roles);
    assert_eq!(stamp.reference_ids(), &[roles.reference]);
    assert_eq!(stamp.target_ids(), &ids);
    let plan = Plan::prepare(&stamp, Time::ZERO, Time::ZERO, 4800).unwrap();
    assert_eq!(plan.deltas[0], Time::from_millis(-1300));
    let mut expected = before.project.clone();
    for id in ids {
        let at = expected.timeline.find(id).unwrap();
        let clip = &mut expected.timeline.tracks[at.track].clips[at.index];
        assert_eq!(clip.start, Time::from_millis(2000));
        clip.start = Time::from_millis(700);
    }
    assert_eq!(plan.root_after.as_ref(), &expected);
    assert_eq!(
        plan.draft.timeline.clip(roles.reference),
        before.project.timeline.clip(roles.reference)
    );
    assert_eq!(Snapshot::of(&app), before);
    assert_eq!(
        movement::apply(&mut app, &stamp, &plan, "Transitive Apply", |a| a
            .alignment_review
            .selection_owner
            .clone())
        .unwrap(),
        movement::ApplyOutcome::Changed
    );
    assert_eq!(app.root_project(), &expected);
    assert_eq!(app.doc.editor.revision(), before.revision + 1);
    assert_eq!(app.state.selection, before.selection);
    assert_eq!(app.state.playhead, before.playhead);
    assert_eq!(app.settings, before.settings);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before.project);
    assert_eq!(app.doc.editor.undo_id(), before.undo);
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &expected);
    fixture.unchanged();
}

#[test]
fn locked_transitive_saved_sync_and_far_edit_members_are_never_silently_omitted() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new(4800);
    for locked_track in [3, 4] {
        let (_, mut app, roles) = fixture.app([1000, 2000]);
        let ids = chain(&mut app, roles);
        app.edit("Lock one transitive member", |project| {
            project.timeline.tracks[locked_track].locked = true;
            Ok(())
        })
        .unwrap();
        let before = Snapshot::of(&app);
        if locked_track == 3 {
            let ordinary = app.project().timeline.edit_group_ids(&[roles.target]);
            assert!(
                !ordinary.contains(&ids[2]),
                "the lower ordinary helper omits this locked sync member"
            );
            assert!(
                !ordinary.contains(&ids[3]),
                "the omitted member's far link is not ordinary movement authority"
            );
        }
        assert!(!identity::eligible(&app, roles));
        assert!(matches!(
            Stamp::capture(&app, roles, &app.alignment_review.selection_owner),
            Err(Error::Locked)
        ));
        assert_eq!(Snapshot::of(&app), before);
    }
    fixture.unchanged();
}

#[test]
fn magnetic_target_and_literal_destination_collision_refuse_without_project_changes() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new(4800);
    let (_, mut app, roles) = fixture.app([1000, 2000]);
    app.edit("Generated magnetic target", |project| {
        let at = project.timeline.find(roles.target).unwrap();
        project.timeline.tracks[at.track].magnetic = true;
        project.timeline.tracks[at.track].clips[at.index].start = Time::ZERO;
        Ok(())
    })
    .unwrap();
    let magnetic = Snapshot::of(&app);
    assert!(!identity::eligible(&app, roles));
    assert!(matches!(
        Stamp::capture(&app, roles, &app.alignment_review.selection_owner),
        Err(Error::Magnetic)
    ));
    assert_eq!(Snapshot::of(&app), magnetic);
    app.edit("Generated collision on nonmagnetic track", |project| {
        let at = project.timeline.find(roles.target).unwrap();
        project.timeline.tracks[at.track].magnetic = false;
        project.timeline.tracks[at.track].clips[at.index].start = Time::from_millis(2000);
        let mut blocker = project.timeline.clip(roles.target).unwrap().clone();
        blocker.start = Time::from_millis(500);
        blocker.duration = Time::from_millis(500);
        project.timeline.insert_clip(at.track, blocker)?;
        Ok(())
    })
    .unwrap();
    let before = Snapshot::of(&app);
    assert!(identity::eligible(&app, roles));
    let stamp = capture(&app, roles);
    assert!(matches!(
        Plan::prepare(&stamp, Time::ZERO, Time::ZERO, 4800),
        Err(Error::Edit(ct_model::EditError::Overlap))
    ));
    assert_eq!(Snapshot::of(&app), before);
    fixture.unchanged();
}

#[test]
fn completed_unpublished_audition_refuses_changed_unselected_media_metadata_and_reaps() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new(4800);
    let (ctx, mut app, roles) = fixture.app([1000, 2000]);
    let unused = fixture.directory.path().join("unselected-unused.wav");
    std::fs::write(&unused, &fixture.bytes[0]).unwrap();
    app.import_files(vec![unused.clone()]);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        paint(&mut app, &ctx);
        if app.root_project().media.len() == 3
            && app.root_project().media.iter().all(|item| {
                app.media.get(item.id).is_some_and(|entry| {
                    entry.status == crate::media_library::EntryStatus::Ready
                        && entry.waveform.is_some()
                })
            })
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "unused generated source must reach actual Ready adoption"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    app.set_selection(vec![roles.reference, roles.target]);
    assign(&mut app, roles);
    assert!(
        app.root_project()
            .timeline
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .all(|clip| clip.source.media_id().is_none_or(|id| app
                .root_project()
                .media(id)
                .unwrap()
                .path
                != unused))
    );
    let before = Snapshot::of(&app);
    assert!(start(&mut app, &ctx));
    retire(&mut app, &ctx);
    assert_eq!(app.alignment_review.phase(), Phase::Ready);
    assert_eq!(Snapshot::of(&app), before);
    let (output, sink, mut device) = ct_audio::manual_output(16_000);
    assert!(audition_with(
        &mut app,
        &ctx,
        audition::Mode::Original,
        || Ok((output, sink))
    ));
    assert!(
        app.alignment_review
            .audition_files
            .iter()
            .any(|(path, _)| path == &unused)
    );
    assert!(!app.alignment_review.is_auditioning());
    let deadline = Instant::now() + Duration::from_secs(20);
    while !app.alignment_review.render.as_ref().unwrap().is_finished() {
        assert!(
            Instant::now() < deadline,
            "actual paired audition render must finish"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    // No controller update has joined/published this complete render yet.
    assert!(app.alignment_review.render.is_some());
    assert!(app.alignment_review.rendered.is_none());
    assert_eq!(device.ready_frames(), 0);
    std::fs::OpenOptions::new()
        .append(true)
        .open(&unused)
        .unwrap()
        .write_all(&[0x3f])
        .unwrap();
    assert_eq!(
        std::fs::metadata(&unused).unwrap().len(),
        fixture.bytes[0].len() as u64 + 1
    );
    assert!(
        current(&app),
        "selected-pair/root ownership remains unchanged; only independent audition dependency metadata differs"
    );
    update(&mut app, &ctx);
    assert_eq!(app.alignment_review.phase(), Phase::Stale);
    assert!(
        app.alignment_review.render.is_none(),
        "the actual completed worker is joined"
    );
    assert!(app.alignment_review.output.is_none());
    assert!(app.alignment_review.rendered.is_none());
    assert!(app.alignment_review.draft.is_none());
    assert!(!can_apply(&app));
    assert!(!app.alignment_review.is_auditioning());
    let mut silence = [1.0; 128];
    device.pull(&mut silence);
    assert_eq!(silence, [0.0; 128]);
    assert_eq!(Snapshot::of(&app), before);
    fixture.unchanged();
}
