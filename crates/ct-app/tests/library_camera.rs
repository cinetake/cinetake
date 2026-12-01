//! Composition-library extraction preserves the camera and independent layer spaces.
use ct_app::asset_library::{AssetKind, selection};
use ct_model::{Clip, ClipId, ClipSource, Project, Time};
use serde_json::{Value, json};

fn clip_mut(project: &mut Project, id: ClipId) -> &mut Clip {
    let at = project.timeline.find(id).unwrap();
    &mut project.timeline.tracks[at.track].clips[at.index]
}

fn fixture() -> (Project, Vec<ClipId>) {
    let mut project = Project::default();
    let mut ids = Vec::new();
    for (track, color) in [[180, 40, 30, 255], [40, 150, 200, 255]]
        .into_iter()
        .enumerate()
    {
        ids.push(
            project
                .timeline
                .insert_clip(
                    track,
                    Clip::new(
                        Time::from_seconds(2.0),
                        Time::from_seconds(4.0),
                        ClipSource::Color(color),
                        Time::ZERO,
                        None,
                    ),
                )
                .unwrap(),
        );
    }
    let mut stored = serde_json::to_value(project).unwrap();
    stored["timeline"]["camera"] = json!({"view": {
        "value": {"center": [0.5, 0.5], "extent": 1.0},
        "keyframes": [
            {"time": 0, "value": {"center": [0.5, 0.5], "extent": 1.0}, "easing": "Linear"},
            {"time": Time::from_seconds(8.0).ticks(), "value": {"center": [0.6, 0.5], "extent": 0.4}, "easing": "Linear"}
        ]
    }});
    stored["timeline"]["tracks"][1]["camera_exempt"] = json!(true);
    (serde_json::from_value(stored).unwrap(), ids)
}

#[test]
fn composition_asset_retains_camera_and_mixed_track_exemptions() {
    let (project, ids) = fixture();
    let asset = selection::capture(&project, &ids, AssetKind::Composition).unwrap();
    let stored = serde_json::to_value(&asset).unwrap();
    assert!(
        stored["timeline"]["camera"].is_object(),
        "composition camera must be captured"
    );
    let tracks = stored["timeline"]["tracks"].as_array().unwrap();
    assert_eq!(
        tracks
            .iter()
            .filter(|track| track["camera_exempt"] == Value::Bool(true))
            .count(),
        1
    );
    assert_eq!(asset.timeline.end(), Time::from_seconds(4.0));
    assert_eq!(asset.required_version(), 10);
    let original = project.timeline.camera.as_ref().unwrap();
    let captured = asset.timeline.camera.as_ref().unwrap();
    for sample in 0..=128 {
        let time = Time::from_seconds(f64::from(sample) / 32.0);
        let expected = original.at(time + Time::from_seconds(2.0));
        let actual = captured.at(time);
        assert!((actual.extent - expected.extent).abs() <= 5e-7);
        for axis in 0..2 {
            assert!((actual.center[axis] - expected.center[axis]).abs() <= 5e-7);
        }
    }
}

#[test]
fn template_asset_retains_camera_without_flattening_the_timeline() {
    let (project, _) = fixture();
    let asset = selection::capture(&project, &[], AssetKind::Template).unwrap();
    let stored = serde_json::to_value(&asset).unwrap();
    assert!(stored["timeline"]["camera"].is_object());
    assert_eq!(
        stored["timeline"]["tracks"][1]["camera_exempt"],
        json!(true)
    );
    assert_eq!(asset, project);
}

#[test]
fn saved_camera_assets_reopen_as_independent_nested_instances() {
    let (project, ids) = fixture();
    let asset = selection::capture(&project, &ids, AssetKind::Composition).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let library = ct_app::asset_library::AssetLibrary::new(directory.path().join("library"));
    let entry = library
        .save("Camera composition", AssetKind::Composition, &asset)
        .unwrap();
    let loaded = library.load(&entry.id).unwrap();
    assert_eq!(loaded.timeline, asset.timeline);
    assert_eq!(loaded.required_version(), 10);

    let mut destination = Project::default();
    let first = selection::insert(&mut destination, &loaded, "First", 0, Time::ZERO).unwrap();
    let second = selection::insert(
        &mut destination,
        &loaded,
        "Second",
        0,
        Time::from_seconds(5.0),
    )
    .unwrap();
    let ClipSource::Group(group) = &mut clip_mut(&mut destination, first).source else {
        panic!("composition instance must retain a group boundary");
    };
    group.timeline.camera.as_mut().unwrap().view.keyframes[0]
        .value
        .extent = 0.7;
    let ClipSource::Group(group) = &destination.timeline.clip(second).unwrap().source else {
        panic!("second composition instance must retain a group boundary");
    };
    assert_eq!(group.timeline.camera, loaded.timeline.camera);
    destination.timeline.validate().unwrap();
}

#[test]
fn mixed_camera_asset_pixels_match_before_and_after_capture_and_insertion() {
    use ct_engine::{composition::build_scene, scene_cache::SceneCache};
    use ct_render::{Compositor, RenderTarget, headless_device};

    let (mut project, ids) = fixture();
    project.settings.canvas = [256, 192];
    project.settings.background = [11, 15, 24, 255];
    let first = clip_mut(&mut project, ids[0]);
    first.transform.scale.value = 0.4;
    first.transform.position.value = [-35.0, 5.0];
    let second = clip_mut(&mut project, ids[1]);
    second.transform.scale.value = 0.2;
    second.transform.position.value = [70.0, -40.0];
    let cue = project.timeline.captions.add(
        Time::from_seconds(2.0),
        Time::from_seconds(6.0),
        "Fixed caption".into(),
    );
    let style = &mut project.timeline.captions.cue_mut(cue).unwrap().style;
    style.text.size = 12.0;
    style.margin = 8.0;
    let asset = selection::capture(&project, &ids, AssetKind::Composition).unwrap();
    let mut inserted = Project::default();
    inserted.settings = project.settings.clone();
    selection::insert(
        &mut inserted,
        &asset,
        "Camera composition",
        0,
        Time::from_seconds(1.0),
    )
    .unwrap();

    let gpu = headless_device().unwrap();
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
    let target = RenderTarget::new(&gpu.device, project.settings.canvas);
    let render = |project: &Project, time: Time, compositor: &mut Compositor| {
        let scene = build_scene(project, time, 1.0, &mut SceneCache::new(), |_| None);
        compositor.render(&scene, &target);
        target.read_rgba(&gpu.device, &gpu.queue)
    };
    for seconds in [0.0, 0.5, 1.75, 3.875] {
        let time = Time::from_seconds(seconds);
        let original = render(&project, time + Time::from_seconds(2.0), &mut compositor);
        let extracted = render(&asset, time, &mut compositor);
        let nested = render(&inserted, time + Time::from_seconds(1.0), &mut compositor);
        for (kind, actual) in [("captured", extracted), ("inserted", nested)] {
            let difference = original.iter().zip(&actual).position(|(a, b)| a != b);
            assert!(
                difference.is_none(),
                "{kind} camera frame at {seconds}: byte {difference:?}"
            );
        }
    }
}
