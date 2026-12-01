use super::*;

fn rejects(project: Project) {
    assert!(project.timeline.validate().is_err());
    assert!(matches!(
        project.to_json(None),
        Err(ProjectError::Invalid(_))
    ));
    // Serialize directly to bypass the checked save path; load must check too.
    let raw = serde_json::to_string(&project).unwrap();
    assert!(matches!(
        Project::from_json(&raw, None),
        Err(ProjectError::Invalid(_))
    ));
}

#[test]
fn missing_and_ambiguous_immediate_targets_are_rejected_on_save_and_load() {
    let mut missing = project(Annotation::audio_level_bars());
    annotation_mut(&mut missing.timeline, 0).audio_source = Source::TrackPreMaster(TrackId(999));
    rejects(missing);

    let mut ambiguous = project(Annotation::audio_waveform());
    let duplicate = ambiguous.timeline.tracks[0].id;
    ambiguous.timeline.tracks[1].id = duplicate;
    // Legacy duplicate IDs remain accepted until a binding makes them ambiguous.
    ambiguous.timeline.validate().unwrap();
    ambiguous.to_json(None).unwrap();
    annotation_mut(&mut ambiguous.timeline, 0).audio_source = Source::TrackPreMaster(duplicate);
    rejects(ambiguous);
}

#[test]
fn sibling_or_ancestor_matches_cannot_resolve_a_local_reference() {
    let mut project = Project::default();
    project.timeline.tracks[1].id = TrackId(800);
    let mut sibling = Timeline::with_tracks(1);
    sibling.tracks[0].id = TrackId(800);
    insert_group(&mut project.timeline, 0, sibling);
    let mut owner = Timeline::with_tracks(1);
    let mut value = Annotation::audio_spectrum();
    value.audio_source = Source::TrackPreMaster(TrackId(800));
    insert(&mut owner, 0, value);
    insert_group(&mut project.timeline, 1, owner);
    rejects(project);
}

#[test]
fn equal_numbers_in_other_scopes_do_not_make_valid_local_binding_ambiguous() {
    let local = bound_timeline();
    let target = local.tracks[1].id;
    let mut project = Project::default();
    project.timeline.tracks[0].id = target;
    insert_group(&mut project.timeline, 0, local.clone());
    insert_group(&mut project.timeline, 1, local);
    project.timeline.validate().unwrap();
    let json = project.to_json(None).unwrap();
    assert_eq!(Project::from_json(&json, None).unwrap(), project);
}

#[test]
fn nonvisualizers_cannot_store_track_or_unbound_audio_sources() {
    for source in [Source::TrackPreMaster(TrackId(1)), Source::Unbound] {
        let mut value = Annotation::shape(ShapeKind::Rectangle, [255; 4]);
        value.audio_source = source;
        rejects(project(value));
    }
    let old = project(Annotation::shape(ShapeKind::Rectangle, [255; 4]));
    old.timeline.validate().unwrap();
    assert_eq!(old.required_version(), 1);
}
