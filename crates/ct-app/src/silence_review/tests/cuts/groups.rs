use super::*;

fn grouped(fixture: &fixture::Fixture, locked: bool) -> (Context, EditorApp, ClipId) {
    let (ctx, mut app) = setup(fixture);
    let selected = app.state.selection[0];
    let mut project = app.root_project().clone();
    let inner = std::mem::take(&mut project.timeline);
    project.timeline.add_track(0);
    project.timeline.add_track(1);
    let mut wrapper = Clip::new(
        ms(30_000),
        ms(2_000),
        ClipSource::Group(Box::new(ct_model::Group::new(inner))),
        ms(2_000),
        Some(ms(6_000)),
    );
    wrapper.speed = Speed::from_factor(2.0);
    let group = project.timeline.insert_clip(0, wrapper).unwrap();
    project
        .timeline
        .insert_clip(1, color(ms(35_000), ms(1_000)))
        .unwrap();
    project
        .timeline
        .captions
        .add(ms(30_000), ms(36_000), "Outer caption".into());
    project.timeline.tracks[0].locked = locked;
    replace_project(&mut app, &ctx, project, group);
    crate::ui::groups::open(&mut app, group);
    assert_eq!(app.doc.editor.path(), &[group]);
    app.state.selection = vec![selected];
    ready(&mut app, &ctx);
    (ctx, app, group)
}

#[test]
fn focused_retimed_group_cut_uses_local_time_and_preserves_outer_window_and_siblings() {
    let fixture = fixture::Fixture::new();
    let (ctx, mut app, group) = grouped(&fixture, false);
    let original = app.root_project().clone();
    choose_inward(&mut app);
    commands::Command::Apply.execute(&mut app, &ctx);
    assert_eq!(app.doc.editor.path(), &[group]);
    let root = app.root_project();
    let parent = root.timeline.clip(group).unwrap();
    let prior = original.timeline.clip(group).unwrap();
    assert_eq!(
        (
            parent.start,
            parent.duration,
            parent.source_in,
            parent.source_len,
            parent.speed
        ),
        (
            prior.start,
            prior.duration,
            prior.source_in,
            prior.source_len,
            prior.speed
        )
    );
    assert_eq!(root.timeline.tracks[1], original.timeline.tracks[1]);
    assert_eq!(root.timeline.captions, original.timeline.captions);
    let ClipSource::Group(inner) = &parent.source else {
        panic!("group lost")
    };
    let spans: Vec<_> = inner.timeline.tracks[0]
        .clips
        .iter()
        .map(|clip| (clip.start, clip.duration, clip.source_in))
        .collect();
    assert_eq!(
        spans,
        [(ms(5_000), ms(50), ms(500)), (ms(5_050), ms(850), ms(800))]
    );
    let edited = root.clone();
    assert_one_undo(&mut app, &ctx, &original, &edited);
}

#[test]
fn locked_ancestor_refuses_even_with_fresh_ready_child_analysis() {
    let fixture = fixture::Fixture::new();
    let (ctx, mut app, _) = grouped(&fixture, true);
    assert!(app.doc.editor.is_scope_locked());
    assert_eq!(app.silence_review.phase(), Phase::Ready);
    select(&mut app, 0);
    assert!(current_cut(&app).is_err());
    assert!(!commands::Command::Apply.enabled(&app));
    assert_rejected_preserves_review(&mut app, &ctx);
}

#[test]
fn leaving_a_ready_group_rejects_queued_apply_without_polling() {
    let fixture = fixture::Fixture::new();
    let (ctx, mut app, _) = grouped(&fixture, false);
    choose_inward(&mut app);
    crate::ui::groups::navigate(&mut app, vec![]);
    app.state.timeline.range = Some((ms(5_050), ms(5_150)));
    assert!(current_cut(&app).is_err());
    assert!(!commands::Command::Apply.enabled(&app));
    assert_rejected_preserves_review(&mut app, &ctx);
}
