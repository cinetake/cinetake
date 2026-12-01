use super::*;
use std::sync::atomic::AtomicBool;

#[test]
fn unicode_package_round_trip_keeps_nested_bound_and_unbound_ids_and_version() {
    let directory = tempfile::Builder::new()
        .prefix("ct-binding-package-")
        .tempdir()
        .unwrap();
    let (fixture, _, view) = fixture(false);
    let mut inside = fixture.timeline;
    let mut unbound = Annotation::audio_spectrum();
    unbound.audio_source = Source::Unbound;
    let unbound_id = inside
        .insert_clip(
            2,
            Clip::new(
                Time::ZERO,
                s(1),
                ClipSource::Annotation(Box::new(unbound)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let mut original = Project::default();
    let wrapper = original
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                s(1),
                ClipSource::Group(Box::new(ct_model::Group::new(inside))),
                Time::ZERO,
                Some(s(1)),
            ),
        )
        .unwrap();
    assert_eq!(
        source(child(&original, wrapper), view),
        Source::TrackPreMaster(child(&original, wrapper).tracks[0].id)
    );
    assert_eq!(
        source(child(&original, wrapper), unbound_id),
        Source::Unbound
    );
    assert_eq!(original.required_version(), 15);
    let package = directory.path().join("Spur Grüße – Дорожка 世界.ctpack");
    let extracted = directory.path().join("Ausgepackt – проект 世界");
    let cancel = AtomicBool::new(false);
    ct_app::project_package::pack(&original, &package, &cancel, |_| {}).unwrap();
    let loaded_path =
        ct_app::project_package::unpack(&package, &extracted, &cancel, |_| {}).unwrap();
    let raw: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&loaded_path).unwrap()).unwrap();
    assert_eq!(raw["version"], 15);
    let loaded = Project::load(&loaded_path).unwrap();
    assert_eq!(
        loaded, original,
        "packing paths must not rewrite any local identity"
    );
    assert_eq!(source(child(&loaded, wrapper), unbound_id), Source::Unbound);

    let mut invalid = original;
    let place = invalid.timeline.find(wrapper).unwrap();
    let ClipSource::Group(group) =
        &mut invalid.timeline.tracks[place.track].clips[place.index].source
    else {
        panic!("group")
    };
    let place = group.timeline.find(view).unwrap();
    let ClipSource::Annotation(annotation) =
        &mut group.timeline.tracks[place.track].clips[place.index].source
    else {
        panic!("annotation")
    };
    annotation.audio_source = Source::TrackPreMaster(ct_model::TrackId(u64::MAX));
    let rejected = directory.path().join("Ungültig – неверно.ctpack");
    let count = std::fs::read_dir(directory.path()).unwrap().count();
    assert!(ct_app::project_package::pack(&invalid, &rejected, &cancel, |_| {}).is_err());
    assert!(!rejected.exists());
    assert_eq!(
        std::fs::read_dir(directory.path()).unwrap().count(),
        count,
        "invalid identity must not leave package or staging artifacts"
    );
    directory.close().unwrap();
}
