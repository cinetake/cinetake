use super::*;

#[test]
fn nested_owner_clock_ignores_annotation_clock_and_composition_keeps_outer_time() {
    let fixture = fixture();
    let project = Arc::new(fixture.project);
    let manifest = ScopeManifest::new(project.clone(), ScopeLimits::default()).unwrap();
    // Explicit two-stage rational arithmetic, not a reference call to the resolver.
    for (outer, local) in [
        (s(9.5), Time::ZERO),
        (s(11.0), s(1.0)),
        (s(11.5), s(1.5)),
        (s(12.0), s(2.0)),
        (s(12.25), s(2.25)),
        (s(14.0), s(3.0) - Time(1)),
    ] {
        assert_eq!(time(&manifest, &fixture.path, fixture.local, outer), local);
        let ScopedRequest::Source(composition) = manifest
            .request(&fixture.path, fixture.composition, outer)
            .unwrap()
        else {
            panic!("composition")
        };
        assert_eq!(composition.time(), outer);
        assert_eq!(composition.source().key, SourceKey::Composition);
        assert!(Arc::ptr_eq(composition.project(), &project));
        let ScopedRequest::Source(track) = manifest
            .request(&fixture.path, fixture.local, outer)
            .unwrap()
        else {
            panic!("track")
        };
        assert_eq!(
            track.source().key,
            SourceKey::LocalTrack {
                scope: fixture.path.clone(),
                track: fixture.target
            }
        );
        let expected_buckets = u64::try_from(local.ticks()).unwrap() / 7_056_000;
        assert_eq!(track.completed_buckets(), expected_buckets);
    }
    // A declaration is not a visibility assertion; this visualizer starts at7s
    // in its owner, while the samples above deliberately request earlier times.
    let negative = Time(i64::MIN);
    let ScopedRequest::Source(request) = manifest
        .request(&fixture.path, fixture.composition, negative)
        .unwrap()
    else {
        panic!("composition")
    };
    assert_eq!(request.time(), negative);
    assert_eq!(request.completed_buckets(), 0);
}

#[test]
fn each_parent_floors_before_the_next_parent_instead_of_multiplying_speeds() {
    let mut fixture = fixture();
    for (path, speed) in [(&fixture.path[..1], 0.5), (&fixture.path[..], 2.0)] {
        let clip = group_mut(&mut fixture.project.timeline, path);
        clip.start = Time::ZERO;
        clip.source_in = Time::ZERO;
        clip.duration = s(2.0);
        clip.source_len = Some(s(20.0));
        clip.speed = Speed::from_factor(speed);
    }
    fixture.project.timeline.validate().unwrap();
    let manifest = ScopeManifest::new(Arc::new(fixture.project), ScopeLimits::default()).unwrap();
    for ticks in [1, 3, 9, 705_601] {
        assert_eq!(
            time(&manifest, &fixture.path, fixture.local, Time(ticks)),
            Time((ticks / 2) * 2),
            "round each ancestor independently"
        );
    }
}

#[test]
fn frozen_group_holds_its_local_bus_while_composition_keeps_advancing() {
    let mut fixture = fixture();
    let outer = group_mut(&mut fixture.project.timeline, &fixture.path[..1]);
    outer.source_in = s(5.0);
    outer.speed = Speed::STILL;
    fixture.project.timeline.validate().unwrap();
    let manifest = ScopeManifest::new(Arc::new(fixture.project), ScopeLimits::default()).unwrap();
    for at in [s(0.0), s(10.25), s(11.0), s(100.0)] {
        assert_eq!(time(&manifest, &fixture.path, fixture.local, at), s(1.5));
        assert_eq!(time(&manifest, &fixture.path, fixture.composition, at), at);
    }
}

#[test]
fn root_local_track_preserves_negative_time_without_a_group_clamp() {
    let mut project = Project::default();
    let target = project.timeline.tracks[1].id;
    let id = annotation(&mut project.timeline, 0, Source::TrackPreMaster(target));
    let manifest = ScopeManifest::new(Arc::new(project), ScopeLimits::default()).unwrap();
    for at in [Time(-1), s(-2.0), Time(i64::MIN)] {
        let ScopedRequest::Source(request) = manifest.request(&[], id, at).unwrap() else {
            panic!("track")
        };
        assert_eq!(request.time(), at);
        assert_eq!(request.completed_buckets(), 0);
    }
}

#[test]
fn unrepresentable_clock_inputs_fail_without_panicking_or_wrapping() {
    let normal = fixture();
    let manifest = ScopeManifest::new(Arc::new(normal.project), ScopeLimits::default()).unwrap();
    for at in [Time(i64::MIN), Time(i64::MAX)] {
        assert!(matches!(
            manifest.request(&normal.path, normal.local, at),
            Err(ScopeError::ClockOverflow)
        ));
    }
    for fault in 0..3 {
        let mut fixture = fixture();
        let outer = group_mut(&mut fixture.project.timeline, &fixture.path[..1]);
        match fault {
            0 => outer.source_in = Time(i64::MAX),
            1 => outer.source_len = Some(Time(-1)),
            _ => outer.start = Time(-1),
        }
        let result = ScopeManifest::new(Arc::new(fixture.project), ScopeLimits::default());
        assert!(matches!(result, Err(ScopeError::InvalidClock(id)) if id == fixture.path[0]));
    }
}

#[test]
fn absent_group_length_preserves_zero_and_frozen_source_map_clamps() {
    for (source_in, speed, checks) in [
        (
            Time::ZERO,
            Speed::STILL,
            [
                (s(0.0), Time::ZERO),
                (s(1.5), Time::ZERO),
                (s(20.0), Time::ZERO),
            ],
        ),
        (
            s(2.0),
            Speed::STILL,
            [
                (s(0.0), s(2.0) - Time(1)),
                (s(1.5), s(2.0) - Time(1)),
                (s(20.0), s(2.0) - Time(1)),
            ],
        ),
        (
            s(1.0),
            Speed::from_factor(0.5),
            [
                (s(0.0), s(0.5)),
                (s(1.5), s(1.25)),
                (s(20.0), s(2.0) - Time(1)),
            ],
        ),
    ] {
        let mut child = Timeline::with_tracks(2);
        let track = child.tracks[0].id;
        let id = annotation(&mut child, 1, Source::TrackPreMaster(track));
        let mut project = Project::default();
        let group = insert_group(&mut project.timeline, 0, child, [1.0, 2.0, 0.0, 1.0, 2.0]);
        let wrapper = group_mut(&mut project.timeline, &[group]);
        wrapper.source_len = None;
        wrapper.source_in = source_in;
        wrapper.speed = speed;
        let manifest = ScopeManifest::new(Arc::new(project), ScopeLimits::default()).unwrap();
        for (outer, expected) in checks {
            assert_eq!(time(&manifest, &[group], id, outer), expected);
        }
        assert!(matches!(
            manifest.request(&[group], id, Time(i64::MIN)),
            Err(ScopeError::ClockOverflow)
        ));
    }
}

#[test]
fn absent_group_length_does_not_relax_checked_source_or_timeline_ends() {
    for source_overflow in [false, true] {
        let mut fixture = fixture();
        let outer = group_mut(&mut fixture.project.timeline, &fixture.path[..1]);
        outer.source_len = None;
        if source_overflow {
            outer.source_in = Time(i64::MAX);
        } else {
            outer.start = Time(i64::MAX);
        }
        assert!(matches!(
            ScopeManifest::new(Arc::new(fixture.project), ScopeLimits::default()),
            Err(ScopeError::InvalidClock(id)) if id == fixture.path[0]
        ));
    }
}
