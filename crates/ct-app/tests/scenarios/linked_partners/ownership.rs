use super::*;

pub(super) fn flow() {
    let (related, ids) = fixture();
    let mut independent = related.timeline.clone();
    independent.unlink_clips(&ids).unwrap();
    assert_eq!(independent.all_clip_ids(), ids);
    assert_eq!(independent.edit_group_ids(&[ids[0]]), [ids[0]]);
    let mut project = Project::default();
    project.settings.canvas = [640, 360];
    let mut groups = Vec::new();
    for (track, timeline) in [related.timeline, independent].into_iter().enumerate() {
        groups.push(
            project
                .timeline
                .insert_clip(
                    track,
                    Clip::new(
                        Time::ZERO,
                        Time::from_seconds(5.0),
                        ClipSource::Group(Box::new(ct_model::timeline::Group::new(timeline))),
                        Time::ZERO,
                        Some(Time::from_seconds(5.0)),
                    ),
                )
                .unwrap(),
        );
    }
    project.timeline.validate().unwrap();
    let mut h = install(project);
    let before = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    for (group, expected) in [
        (groups[0], vec![1, 2]),
        (groups[1], vec![]),
        (groups[0], vec![1, 2]),
    ] {
        ct_app::ui::groups::navigate(app(&mut h), vec![group]);
        h.run_idle();
        zoom(&mut h, 120.0);
        // Focusing a scope increments the navigation revision, without history.
        let revision = app(&mut h).doc.editor.revision();
        assert_eq!(app(&mut h).project().timeline.all_clip_ids(), ids);
        indications(&mut h, &ids, &expected);
        description(
            &h,
            "Companion A",
            false,
            (!expected.is_empty()).then_some("timeline-linked-partner"),
        );
        assert_eq!(app(&mut h).root_project(), &before);
        assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
        assert_eq!(app(&mut h).doc.editor.revision(), revision);
    }
    let (mut replacement, replacement_ids) = fixture();
    replacement.timeline.unlink_clips(&replacement_ids).unwrap();
    assert_eq!(replacement_ids, ids);
    app(&mut h).doc = ct_app::document::Document::new(replacement, None);
    h.run_idle();
    zoom(&mut h, 120.0);
    indications(&mut h, &ids, &[]);
    description(&h, "Companion A", false, None);
}
