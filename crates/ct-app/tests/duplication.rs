use ct_app::duplication;
use ct_app::scoped_editor::ScopedEditor;
use ct_model::{Annotation, Clip, ClipSource, EditError, Project, Time};

fn fixture() -> (Project, ct_model::ClipId, ct_model::ClipId) {
    let mut project = Project::default();
    while project.timeline.tracks.len() < 2 {
        project.timeline.add_track(project.timeline.tracks.len());
    }
    let first = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::from_seconds(1.0),
                Time::from_seconds(2.0),
                ClipSource::Annotation(Box::new(Annotation::text("Original"))),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let second = project
        .timeline
        .insert_clip(
            1,
            Clip::new(
                Time::from_seconds(2.0),
                Time::from_seconds(3.0),
                ClipSource::Color([20, 40, 60, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let link = project.timeline.new_link_id();
    for id in [first, second] {
        let at = project.timeline.find(id).unwrap();
        project.timeline.tracks[at.track].clips[at.index].link = Some(link);
    }
    (project, first, second)
}

#[test]
fn duplicate_keeps_relative_timing_content_and_independent_links_with_one_undo() {
    let (project, first, second) = fixture();
    let mut editor = ScopedEditor::new(project.clone());
    let ids = editor
        .apply_edit("Duplicate", |p| {
            duplication::duplicate(p, &[first, second, first])
        })
        .unwrap();
    assert_eq!(ids.len(), 2);
    let a = editor.project().timeline.clip(ids[0]).unwrap();
    let b = editor.project().timeline.clip(ids[1]).unwrap();
    assert_eq!(a.start, Time::from_seconds(5.0));
    assert_eq!(b.start, Time::from_seconds(6.0));
    assert_eq!(a.source, project.timeline.clip(first).unwrap().source);
    assert_eq!(a.duration, project.timeline.clip(first).unwrap().duration);
    assert_eq!(a.link, b.link);
    assert_ne!(a.link, project.timeline.clip(first).unwrap().link);
    assert_eq!(
        editor.project().timeline.clip(first),
        project.timeline.clip(first)
    );
    assert_eq!(
        editor.project().timeline.clip(second),
        project.timeline.clip(second)
    );
    let duplicated = editor.root_project().clone();
    assert!(editor.undo());
    assert_eq!(editor.root_project(), &project);
    assert!(!editor.can_undo());
    assert!(editor.redo());
    assert_eq!(editor.root_project(), &duplicated);
}

#[test]
fn locked_missing_and_empty_selections_are_atomic() {
    let (mut project, first, second) = fixture();
    project.timeline.tracks[1].locked = true;
    let before = project.clone();
    assert_eq!(
        duplication::duplicate(&mut project, &[first, second]),
        Err(EditError::Locked)
    );
    assert_eq!(project, before);
    assert_eq!(
        duplication::duplicate(&mut project, &[first, ct_model::ClipId(u64::MAX)]),
        Err(EditError::NotFound)
    );
    assert_eq!(project, before);
    assert_eq!(
        duplication::duplicate(&mut project, &[]),
        Err(EditError::Nothing)
    );
    assert_eq!(project, before);
}

#[test]
fn nested_duplicate_retains_content_with_independent_child_ids() {
    let (mut project, first, second) = fixture();
    let group = project.timeline.group_clips(&[first, second]).unwrap();
    let original = project.timeline.clip(group).unwrap().clone();
    let ids = duplication::duplicate(&mut project, &[group]).unwrap();
    let ClipSource::Group(copy) = &project.timeline.clip(ids[0]).unwrap().source else {
        panic!("group")
    };
    let ClipSource::Group(original_group) = &original.source else {
        panic!("group")
    };
    assert_eq!(copy.timeline.end(), original_group.timeline.end());
    assert_ne!(
        copy.timeline.all_clip_ids(),
        original_group.timeline.all_clip_ids()
    );
    assert_eq!(project.timeline.clip(group), Some(&original));
}

#[test]
fn magnetic_duplicate_uses_neutral_tracks_to_keep_links_and_track_properties() {
    let (mut project, first, second) = fixture();
    project.timeline.set_magnetic(0, true).unwrap();
    project.timeline.set_magnetic(1, true).unwrap();
    project.timeline.tracks[0].volume = 0.25;
    project.timeline.tracks[1].muted = true;
    project.timeline.link_clips(&[first, second]).unwrap();
    let source_track = project.timeline.tracks[1].id;
    project.timeline.tracks[0].clips[0].effects.matte = Some(ct_model::matte::Matte {
        source: ct_model::matte::MatteSource::Track(source_track),
        mode: Default::default(),
    });
    let before = project.clone();
    let ids = duplication::duplicate(&mut project, &[first]).unwrap();
    assert_eq!(ids.len(), 2);
    let a = project.timeline.find(ids[0]).unwrap();
    let b = project.timeline.find(ids[1]).unwrap();
    for id in &ids {
        assert_eq!(
            project.timeline.clip(*id).unwrap().start,
            Time::from_seconds(3.0)
        );
    }
    assert_eq!(
        project.timeline.tracks[..before.timeline.tracks.len()],
        before.timeline.tracks
    );
    assert_eq!(project.timeline.tracks[a.track].volume, 0.25);
    assert!(project.timeline.tracks[b.track].muted);
    assert!(!project.timeline.tracks[a.track].magnetic);
    assert_eq!(
        project
            .timeline
            .clip(ids[0])
            .unwrap()
            .effects
            .matte
            .unwrap()
            .source,
        ct_model::matte::MatteSource::Track(project.timeline.tracks[b.track].id)
    );
}
