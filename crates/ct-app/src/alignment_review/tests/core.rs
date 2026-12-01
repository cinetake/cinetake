//! Core controls do not claim matcher, worker or GUI acceptance.
use super::super::{
    identity::{Error, Stamp},
    movement::{ApplyOutcome, Plan},
};
use super::*;

fn capture(app: &EditorApp, roles: identity::Roles) -> Stamp {
    Stamp::capture(app, roles, &app.alignment_review.selection_owner).unwrap()
}

#[test]
fn literal_origins_lag_and_nonnegative_preflight_are_independent_of_analysis() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new(4800);
    let (_, mut app, roles) = fixture.app([10_000, 20_000]);
    app.edit("Literal source offsets", |project| {
        for (id, source_in) in [
            (roles.reference, Time::from_millis(2000)),
            (roles.target, Time::from_millis(7000)),
        ] {
            let at = project.timeline.find(id).unwrap();
            let clip = &mut project.timeline.tracks[at.track].clips[at.index];
            clip.source_in = source_in;
            clip.source_len = None;
        }
        Ok(())
    })
    .unwrap();
    let stamp = capture(&app, roles);
    let plan = Plan::prepare(
        &stamp,
        Time::from_millis(2125),
        Time::from_millis(7625),
        4800,
    )
    .unwrap();
    assert_eq!(plan.deltas[0], Time::from_millis(-10_800));
    assert_eq!(
        plan.draft.timeline.clip(roles.target).unwrap().start,
        Time::from_millis(9200)
    );
    let reverse = Plan::prepare(
        &stamp,
        Time::from_millis(2000),
        Time::from_millis(7000),
        -8000,
    )
    .unwrap();
    assert_eq!(
        reverse.draft.timeline.clip(roles.target).unwrap().start,
        Time::from_millis(10_500)
    );
    assert_eq!(
        Plan::prepare(
            &stamp,
            Time::from_millis(2000),
            Time::from_millis(7000),
            160_001
        )
        .unwrap_err(),
        Error::Clock
    );
}

#[test]
fn same_content_owner_rotation_and_no_change_live_gesture_refuse_without_finishing() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new(4800);
    let (_, mut app, roles) = fixture.app([1000, 2000]);
    let stamp = capture(&app, roles);
    let plan = Plan::prepare(&stamp, Time::ZERO, Time::ZERO, 4800).unwrap();
    let before = Snapshot::of(&app);
    assert!(before.dirty, "this imported fixture is already dirty");
    app.edit_clip_live("Open unchanged field", roles.target, |_| {});
    assert!(app.has_open_live_edit());
    let opened = Snapshot::of(&app);
    assert_eq!(opened.revision, before.revision + 1);
    // Dirty untracked edits advance revision even for an unchanged callback.
    // Compare every other field against the literal pre-gesture snapshot.
    let mut normalized_open = Snapshot::of(&app);
    normalized_open.revision = before.revision;
    assert_eq!(normalized_open, before);
    assert!(!identity::eligible(&app, roles));
    assert_eq!(
        movement::apply(&mut app, &stamp, &plan, "Apply alignment", |a| a
            .alignment_review
            .selection_owner
            .clone())
        .unwrap_err(),
        Error::Stale
    );
    assert!(
        app.has_open_live_edit(),
        "refused Apply must not commit or finish another gesture"
    );
    assert_eq!(
        Snapshot::of(&app),
        opened,
        "refused Apply changes no field or history"
    );
    app.finish_live_edit();
    assert!(!app.has_open_live_edit());
    assert_eq!(
        Snapshot::of(&app),
        opened,
        "unchanged gesture adds no history or revision at finish"
    );
    let fresh = capture(&app, roles);
    app.alignment_review.selection_owner.rotate();
    assert!(!fresh.current(&app, &app.alignment_review.selection_owner));
    assert_eq!(Snapshot::of(&app), opened);
}

#[test]
fn full_locked_sync_closure_refuses_and_provenance_alone_does_not_recouple() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new(4800);
    let (_, mut app, roles) = fixture.app([1000, 2000]);
    let partner = app
        .edit("Generated third partner", |project| {
            project.timeline.add_track(2);
            project.timeline.tracks[2].magnetic = false;
            let mut clip = project.timeline.clip(roles.target).unwrap().clone();
            clip.start = Time::from_millis(2000);
            let partner = project.timeline.insert_clip(2, clip)?;
            let group = ct_model::SyncGroupId(800);
            for id in [roles.target, partner] {
                let at = project.timeline.find(id).unwrap();
                project.timeline.tracks[at.track].clips[at.index].sync_group = Some(group);
            }
            project.timeline.tracks[2].locked = true;
            Ok(partner)
        })
        .unwrap();
    assert!(!identity::eligible(&app, roles));
    assert!(matches!(
        Stamp::capture(&app, roles, &app.alignment_review.selection_owner),
        Err(Error::Locked)
    ));
    app.edit("Unlock partner and retain provenance only", |project| {
        project.timeline.tracks[2].locked = false;
        for id in [roles.target, partner] {
            let at = project.timeline.find(id).unwrap();
            let clip = &mut project.timeline.tracks[at.track].clips[at.index];
            clip.sync_group = None;
            clip.link = Some(ct_model::LinkId(900));
        }
        Ok(())
    })
    .unwrap();
    let stamp = capture(&app, roles);
    assert_eq!(stamp.target_ids(), &[roles.target]);
    let plan = Plan::prepare(&stamp, Time::ZERO, Time::ZERO, 4800).unwrap();
    assert_eq!(
        plan.draft.timeline.clip(partner),
        app.project().timeline.clip(partner)
    );
}

#[test]
fn zero_is_history_noop_and_changed_one_sample_move_is_exact() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new(0);
    let (_, mut app, roles) = fixture.app([1000, 1000]);
    let stamp = capture(&app, roles);
    let plan = Plan::prepare(&stamp, Time::ZERO, Time::ZERO, 0).unwrap();
    let phase = app.transcription_review.phase();
    let before = Snapshot::of(&app);
    assert_eq!(
        movement::apply(&mut app, &stamp, &plan, "No change", |a| a
            .alignment_review
            .selection_owner
            .clone())
        .unwrap(),
        ApplyOutcome::Unchanged
    );
    assert_eq!(Snapshot::of(&app), before);
    assert_eq!(app.transcription_review.phase(), phase);
    let changed = Plan::prepare(&stamp, Time::ZERO, Time::ZERO, 1).unwrap();
    assert_eq!(
        movement::apply(&mut app, &stamp, &changed, "One sample", |a| a
            .alignment_review
            .selection_owner
            .clone())
        .unwrap(),
        ApplyOutcome::Changed
    );
    assert_eq!(
        app.project().timeline.clip(roles.target).unwrap().start,
        Time::from_millis(1000) - Time(44_100)
    );
    assert_eq!(app.doc.editor.revision(), before.revision + 1);
}
