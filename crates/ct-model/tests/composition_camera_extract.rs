use ct_model::camera::{CameraView, CompositionCamera};
use ct_model::{Animatable, Clip, ClipSource, Easing, Keyframe, Time, Timeline};

fn t(s: f64) -> Time {
    Time::from_seconds(s)
}

#[test]
fn extraction_preserves_mixed_roles_and_rebases_camera_captions_and_markers() {
    let mut timeline = Timeline::with_tracks(2);
    let ids: Vec<_> = (0..2)
        .map(|index| {
            timeline
                .insert_clip(
                    index,
                    Clip::new(
                        t(2.0),
                        t(3.0),
                        ClipSource::Color([255; 4]),
                        Time::ZERO,
                        None,
                    ),
                )
                .unwrap()
        })
        .collect();
    timeline.tracks[1].camera_exempt = true;
    timeline.camera = Some(CompositionCamera {
        view: Animatable {
            value: CameraView::default(),
            keyframes: vec![
                Keyframe {
                    time: Time::ZERO,
                    value: CameraView::default(),
                    easing: Easing::EaseOut,
                },
                Keyframe {
                    time: t(10.0),
                    value: CameraView {
                        center: [0.2, 0.3],
                        extent: 0.2,
                    },
                    easing: Easing::Linear,
                },
            ],
        },
    });
    timeline
        .captions
        .add(t(1.0), t(3.0), "Intersects start".into());
    timeline
        .captions
        .add(t(4.0), t(6.0), "Intersects end".into());
    timeline.add_marker(t(3.0), "Chapter");
    let before = timeline.clone();
    let asset = timeline.extract_composition(&ids).unwrap();
    assert_eq!(timeline, before);
    assert_eq!((asset.start, asset.duration), (t(2.0), t(3.0)));
    assert!(!asset.timeline.tracks[0].camera_exempt);
    assert!(asset.timeline.tracks[1].camera_exempt);
    assert_eq!(asset.timeline.tracks[0].clips[0].start, Time::ZERO);
    assert_eq!(asset.timeline.captions.cues[0].start, Time::ZERO);
    assert_eq!(asset.timeline.captions.cues[1].end, t(3.0));
    assert!(!asset.timeline.captions.camera_follow);
    assert_eq!(asset.timeline.markers[0].time, t(1.0));
    for n in 0..=300 {
        let at = t(f64::from(n) / 100.0);
        let expected = before.camera.as_ref().unwrap().at(at + t(2.0));
        let actual = asset.timeline.camera.as_ref().unwrap().at(at);
        for axis in 0..2 {
            assert!((expected.center[axis] - actual.center[axis]).abs() < 0.00002);
        }
        assert!((expected.extent - actual.extent).abs() < 0.00002);
    }
    asset.timeline.validate().unwrap();
}

#[test]
fn extraction_rejects_external_dependencies_without_changing_any_source() {
    let mut timeline = Timeline::with_tracks(2);
    let ids: Vec<_> = (0..2)
        .map(|index| {
            timeline
                .insert_clip(
                    index,
                    Clip::new(
                        Time::ZERO,
                        t(3.0),
                        ClipSource::Color([255; 4]),
                        Time::ZERO,
                        None,
                    ),
                )
                .unwrap()
        })
        .collect();
    timeline.tracks[1].clips[0].effects.matte = Some(ct_model::matte::Matte {
        source: ct_model::matte::MatteSource::Track(timeline.tracks[0].id),
        mode: ct_model::matte::MatteMode::Alpha,
    });
    let before = timeline.clone();
    assert!(timeline.extract_composition(&[ids[1]]).is_err());
    assert_eq!(timeline, before);
    assert!(timeline.extract_composition(&ids).is_ok());
}
