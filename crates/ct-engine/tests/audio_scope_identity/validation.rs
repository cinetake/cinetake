use super::*;

#[test]
fn build_rejects_missing_or_ambiguous_local_tracks_without_borrowing_another_scope() {
    let mut missing = Project::default();
    add(
        &mut missing.timeline,
        0,
        bound(Annotation::audio_level_bars(), TrackId(900)),
    );
    assert!(matches!(
        ScopeManifest::new(Arc::new(missing), ScopeLimits::default()),
        Err(ScopeError::MissingTrack(TrackId(900)))
    ));

    let mut ambiguous = Project::default();
    let target = ambiguous.timeline.tracks[0].id;
    ambiguous.timeline.tracks[1].id = target;
    add(
        &mut ambiguous.timeline,
        0,
        bound(Annotation::audio_spectrum(), target),
    );
    assert!(
        matches!(ScopeManifest::new(Arc::new(ambiguous), ScopeLimits::default()), Err(ScopeError::AmbiguousTrack(found)) if found == target)
    );

    let mut parent = Project::default();
    parent.timeline.tracks[1].id = TrackId(900);
    let mut child = Timeline::with_tracks(1);
    add(
        &mut child,
        0,
        bound(Annotation::audio_waveform(), TrackId(900)),
    );
    group(&mut parent.timeline, 0, child);
    assert!(matches!(
        ScopeManifest::new(Arc::new(parent), ScopeLimits::default()),
        Err(ScopeError::MissingTrack(TrackId(900)))
    ));
}

#[test]
fn duplicate_clip_ids_are_rejected_in_their_own_timeline_even_without_audio_demand() {
    let mut project = Project::default();
    let duplicate = add(
        &mut project.timeline,
        0,
        Annotation::shape(ShapeKind::Rectangle, [255; 4]),
    );
    add(
        &mut project.timeline,
        1,
        Annotation::shape(ShapeKind::Ellipse, [255; 4]),
    );
    project.timeline.tracks[1].clips[0].id = duplicate;
    assert!(
        matches!(ScopeManifest::new(Arc::new(project), ScopeLimits::default()), Err(ScopeError::AmbiguousClip(found)) if found == duplicate)
    );
}

#[test]
fn wrong_annotation_kind_cannot_carry_a_nondefault_binding() {
    for binding in [Binding::TrackPreMaster(TrackId(1)), Binding::Unbound] {
        let mut project = Project::default();
        let mut value = Annotation::shape(ShapeKind::Rectangle, [255; 4]);
        value.audio_source = binding;
        let id = add(&mut project.timeline, 0, value);
        assert!(
            matches!(ScopeManifest::new(Arc::new(project), ScopeLimits::default()), Err(ScopeError::NotVisualizer(found)) if found == id)
        );
    }
}

#[test]
fn request_errors_identify_missing_non_group_and_non_visualizer_paths() {
    let mut project = Project::default();
    let root_shape = add(
        &mut project.timeline,
        0,
        Annotation::shape(ShapeKind::Rectangle, [255; 4]),
    );
    let mut child = Timeline::with_tracks(1);
    let child_visualizer = add(&mut child, 0, Annotation::audio_level_bars());
    let group_id = group(&mut project.timeline, 1, child);
    let manifest = manifest(project);
    let absent = ClipId(900);
    assert!(
        matches!(manifest.request(&[absent], child_visualizer, Time::ZERO), Err(ScopeError::MissingClip(found)) if found == absent)
    );
    assert!(
        matches!(manifest.request(&[root_shape], child_visualizer, Time::ZERO), Err(ScopeError::NotGroup(found)) if found == root_shape)
    );
    assert!(
        matches!(manifest.request(&[], root_shape, Time::ZERO), Err(ScopeError::NotVisualizer(found)) if found == root_shape)
    );
    assert!(
        matches!(manifest.request(&[group_id], absent, Time::ZERO), Err(ScopeError::MissingClip(found)) if found == absent)
    );
    // A root group is not a visualizer; its child cannot be found implicitly.
    assert!(
        matches!(manifest.request(&[], group_id, Time::ZERO), Err(ScopeError::NotVisualizer(found)) if found == group_id)
    );
}

#[test]
fn nesting_limit_is_enforced_before_an_unbounded_recursive_walk() {
    let mut timeline = Timeline::with_tracks(1);
    add(&mut timeline, 0, Annotation::audio_level_bars());
    for _ in 0..=ct_model::timeline::MAX_GROUP_DEPTH {
        let mut parent = Timeline::with_tracks(1);
        group(&mut parent, 0, timeline);
        timeline = parent;
    }
    let mut project = Project::default();
    project.timeline = timeline;
    assert!(matches!(
        ScopeManifest::new(Arc::new(project), ScopeLimits::default()),
        Err(ScopeError::NestingLimit)
    ));
}
