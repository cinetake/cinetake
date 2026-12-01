use super::*;

#[test]
fn actual_nested_scene_animation_witnesses_the_same_local_time_including_transition_tail() {
    let mut fixture = fixture();
    let transition = ct_model::transition::Transition {
        kind: ct_model::transition::TransitionKind::Fade,
        duration: s(1.0),
        easing: None,
    };
    group_mut(&mut fixture.project.timeline, &fixture.path[..1])
        .transitions
        .end = Some(transition);
    let mut after = Clip::new(
        s(12.0),
        s(2.0),
        ClipSource::Color([230, 230, 230, 255]),
        Time::ZERO,
        None,
    );
    after.transitions.start = Some(transition);
    fixture.project.timeline.insert_clip(0, after).unwrap();
    fixture.project.timeline.validate().unwrap();
    let project = Arc::new(fixture.project);
    let manifest = ScopeManifest::new(project.clone(), ScopeLimits::default()).unwrap();
    for (at, expected_time, expected_opacity) in [
        (s(11.0), s(1.0), 0.1),
        (s(11.5), s(1.5), 0.15),
        (s(12.25), s(2.25), 0.225),
    ] {
        let mut cache = SceneCache::new();
        let scene = build_scene_with_options(
            &project,
            at,
            1.0,
            &mut cache,
            |_| None,
            SceneOptions::default(),
        );
        let mut opacities = Vec::new();
        stamp_opacities(&scene.layers, &mut opacities);
        assert_eq!(
            opacities.len(),
            1,
            "actual scene must traverse the generated inner color"
        );
        assert!(
            (opacities[0] - expected_opacity).abs() < 1e-6,
            "{opacities:?}"
        );
        assert_eq!(
            time(&manifest, &fixture.path, fixture.local, at),
            expected_time
        );
    }
}

#[test]
fn hidden_group_needed_as_a_matte_keeps_its_local_clock_and_manifest_entry() {
    let mut fixture = fixture();
    fixture.project.timeline.tracks[0].hidden = true;
    let matte_track = fixture.project.timeline.tracks[0].id;
    let mut visible = Clip::new(
        s(10.0),
        s(2.0),
        ClipSource::Color([220, 220, 220, 255]),
        Time::ZERO,
        None,
    );
    visible.effects.matte = Some(ct_model::matte::Matte {
        source: ct_model::matte::MatteSource::Track(matte_track),
        mode: ct_model::matte::MatteMode::Alpha,
    });
    fixture.project.timeline.insert_clip(1, visible).unwrap();
    fixture.project.timeline.validate().unwrap();
    let project = Arc::new(fixture.project);
    let manifest = ScopeManifest::new(project.clone(), ScopeLimits::default()).unwrap();
    let at = s(11.5);
    assert!(
        ct_engine::mattes::required_clips(&project, at)
            .iter()
            .any(|(_, clip)| clip.id == fixture.path[0])
    );
    let scene = build_scene_with_options(
        &project,
        at,
        1.0,
        &mut SceneCache::new(),
        |_| None,
        SceneOptions::default(),
    );
    assert!(
        scene.layers.iter().any(|layer| layer.matte.is_some()),
        "actual matte assembly is exercised"
    );
    let mut opacities = Vec::new();
    stamp_opacities(&scene.layers, &mut opacities);
    assert_eq!(opacities.len(), 1);
    assert!((opacities[0] - 0.15).abs() < 1e-6);
    assert_eq!(time(&manifest, &fixture.path, fixture.local, at), s(1.5));
}
