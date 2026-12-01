use super::*;

#[test]
fn borrowed_resolutions_keep_their_immutable_project_and_source_after_another_candidate() {
    let mut original = Project::default();
    original.timeline.add_track(2);
    let first_target = original.timeline.tracks[1].id;
    let second_target = original.timeline.tracks[2].id;
    let id = add(
        &mut original.timeline,
        0,
        bound(Annotation::audio_waveform(), first_target),
    );
    let first_project = Arc::new(original);
    let first = ScopeManifest::new(first_project.clone(), ScopeLimits::default()).unwrap();
    let ScopedRequest::Source(held) = first.request(&[], id, Time::from_millis(230)).unwrap()
    else {
        panic!("source");
    };
    let mut edited = first_project.as_ref().clone();
    set_binding(&mut edited, id, Binding::TrackPreMaster(second_target));
    let second_project = Arc::new(edited);
    let second = ScopeManifest::new(second_project.clone(), ScopeLimits::default()).unwrap();
    let ScopedRequest::Source(new) = second.request(&[], id, Time::from_millis(810)).unwrap()
    else {
        panic!("source");
    };
    assert_eq!(held.source().key, local(&[], first_target));
    assert_eq!(held.time(), Time::from_millis(230));
    assert_eq!(held.completed_buckets(), 23);
    assert!(Arc::ptr_eq(held.project(), &first_project));
    assert!(std::ptr::eq(held.source(), &first.sources()[0]));
    assert_eq!(new.source().key, local(&[], second_target));
    assert_eq!(new.time(), Time::from_millis(810));
    assert_eq!(new.completed_buckets(), 81);
    assert!(Arc::ptr_eq(new.project(), &second_project));
    assert!(!Arc::ptr_eq(new.project(), held.project()));

    let mut invalid = second_project.as_ref().clone();
    set_binding(&mut invalid, id, Binding::TrackPreMaster(TrackId(999)));
    assert!(matches!(
        ScopeManifest::new(Arc::new(invalid), ScopeLimits::default()),
        Err(ScopeError::MissingTrack(TrackId(999)))
    ));
    assert_eq!(first.sources()[0].key, local(&[], first_target));
    assert_eq!(second.sources()[0].key, local(&[], second_target));
    assert!(Arc::ptr_eq(held.project(), &first_project));
}

#[test]
fn manifest_holds_the_exact_arc_and_external_copy_on_write_cannot_change_its_snapshot() {
    let mut project = Project::default();
    let target = project.timeline.tracks[1].id;
    let id = add(
        &mut project.timeline,
        0,
        bound(Annotation::audio_spectrum(), target),
    );
    let mut shared = Arc::new(project);
    let manifest = ScopeManifest::new(shared.clone(), ScopeLimits::default()).unwrap();
    assert!(Arc::ptr_eq(manifest.project(), &shared));
    set_binding(Arc::make_mut(&mut shared), id, Binding::Unbound);
    assert!(!Arc::ptr_eq(manifest.project(), &shared));
    let ScopedRequest::Source(request) = manifest.request(&[], id, Time::ZERO).unwrap() else {
        panic!("old snapshot remains bound");
    };
    assert_eq!(request.source().key, local(&[], target));
    assert!(Arc::ptr_eq(request.project(), manifest.project()));
    let replacement = ScopeManifest::new(shared, ScopeLimits::default()).unwrap();
    assert!(replacement.sources().is_empty());
    assert!(matches!(
        replacement.request(&[], id, Time::ZERO).unwrap(),
        ScopedRequest::Unbound
    ));
}
