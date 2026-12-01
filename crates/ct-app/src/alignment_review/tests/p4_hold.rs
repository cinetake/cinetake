//! Narrow shared test access, not a production API or a valid coexisting UI flow.
use super::*;

pub(crate) fn with_pair(run: impl FnOnce(&mut EditorApp, &Context, [ClipId; 2])) {
    let fixture = Fixture::new(0);
    let (ctx, mut app, roles) = fixture.app([1000, 1000]);
    run(&mut app, &ctx, [roles.reference, roles.target]);
    fixture.unchanged();
}

pub(crate) fn apply_literal(app: &mut EditorApp, ids: [ClipId; 2], lag: i64) -> bool {
    let roles = identity::Roles {
        reference: ids[0],
        target: ids[1],
    };
    let stamp =
        identity::Stamp::capture(app, roles, &app.alignment_review.selection_owner).unwrap();
    let plan = movement::Plan::prepare(&stamp, Time::ZERO, Time::ZERO, lag).unwrap();
    let before = Snapshot::of(app);
    let result = movement::apply(app, &stamp, &plan, "Held P4 alignment witness", |app| {
        app.alignment_review.selection_owner.clone()
    })
    .unwrap();
    match result {
        movement::ApplyOutcome::Unchanged => {
            assert_eq!(Snapshot::of(app), before);
            false
        }
        movement::ApplyOutcome::Changed => {
            assert_eq!(app.doc.editor.revision(), before.revision + 1);
            assert_eq!(
                app.project().timeline.clip(ids[1]).unwrap().start,
                Time::from_millis(1000) - Time(44_100)
            );
            true
        }
    }
}
