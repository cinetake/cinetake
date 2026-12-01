use ct_model::camera::{CameraView, CompositionCamera};
use ct_model::{Animatable, Clip, ClipSource, Easing, Keyframe, MediaId, Speed, Time, Timeline};

fn t(s: f64) -> Time {
    Time::from_seconds(s)
}
fn camera(easing: Easing) -> CompositionCamera {
    CompositionCamera {
        view: Animatable {
            value: CameraView::default(),
            keyframes: vec![
                Keyframe {
                    time: t(0.0),
                    value: CameraView {
                        center: [0.1, 0.2],
                        extent: 0.05,
                    },
                    easing,
                },
                Keyframe {
                    time: t(10.0),
                    value: CameraView {
                        center: [0.9, 0.8],
                        extent: 0.05,
                    },
                    easing,
                },
            ],
        },
    }
}
fn timeline(easing: Easing) -> Timeline {
    let mut timeline = Timeline::with_tracks(2);
    timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                t(10.0),
                ClipSource::Media {
                    media: MediaId(1),
                    video_stream: Some(0),
                    audio_stream: None,
                },
                Time::ZERO,
                Some(t(30.0)),
            ),
        )
        .unwrap();
    timeline.camera = Some(camera(easing));
    timeline
}
fn pixels(a: CameraView, b: CameraView) -> f64 {
    let extent = f64::from(a.extent.min(b.extent));
    a.center
        .into_iter()
        .zip(b.center)
        .map(|(a, b)| (f64::from(a) - f64::from(b)).abs())
        .fold(0.0, f64::max)
        * 16384.0
        / extent
        + (f64::from(a.extent) - f64::from(b.extent)).abs() * 8192.0 / extent
}
fn reference(
    timeline: &Timeline,
    original: &CompositionCamera,
    from: f64,
    to: f64,
    map: impl Fn(Time) -> Time,
) {
    let edited = timeline.camera.as_ref().unwrap();
    for n in 0..=2000 {
        let now = t(from + (to - from) * f64::from(n) / 2000.0);
        let error = pixels(edited.at(now), original.at(map(now)));
        assert!(error <= 0.2, "{now:?}: {error} px");
    }
    assert!(
        edited.view.keyframes.len() < 16_384,
        "bounded adaptive key growth"
    );
}

#[test]
fn global_ripple_cut_preserves_both_sides_of_an_eased_segment_without_inner_keys() {
    for easing in Easing::ALL {
        let mut timeline = timeline(easing);
        let original = timeline.camera.clone().unwrap();
        timeline.delete_range(t(2.3), t(5.7), None, true).unwrap();
        reference(&timeline, &original, 0.0, 6.6, |now| {
            if now < t(2.3) { now } else { now + t(3.4) }
        });
        for now in [t(2.3) - Time(1), t(2.3), t(2.3) + Time(1)] {
            let source = if now < t(2.3) { now } else { now + t(3.4) };
            assert!(
                pixels(
                    timeline.camera.as_ref().unwrap().at(now),
                    original.at(source)
                ) <= 0.2
            );
        }
    }
}

#[test]
fn global_range_speed_keeps_original_camera_curve_at_twenty_times_zoom() {
    for easing in Easing::ALL {
        let mut timeline = timeline(easing);
        let original = timeline.camera.clone().unwrap();
        timeline
            .speed_range(t(2.0), t(6.0), Speed::from_factor(2.0), None, None)
            .unwrap();
        reference(&timeline, &original, 0.0, 8.0, |now| {
            if now <= t(2.0) {
                now
            } else if now >= t(4.0) {
                now + t(2.0)
            } else {
                t(2.0) + Time((now - t(2.0)).ticks() * 2)
            }
        });
    }
}

#[test]
fn global_freeze_holds_camera_then_resumes_the_same_curve() {
    for easing in Easing::ALL {
        let mut timeline = timeline(easing);
        let original = timeline.camera.clone().unwrap();
        timeline.freeze_frame(t(3.0), t(2.0)).unwrap();
        reference(&timeline, &original, 0.0, 12.0, |now| {
            if now < t(3.0) {
                now
            } else if now < t(5.0) {
                t(3.0)
            } else {
                now - t(2.0)
            }
        });
    }
}

#[test]
fn local_ripple_and_range_speed_leave_independent_camera_byte_identical() {
    let mut timeline = timeline(Easing::EaseInOut);
    let original = timeline.camera.clone();
    timeline
        .delete_range(t(2.0), t(3.0), Some(&[0]), true)
        .unwrap();
    assert_eq!(timeline.camera, original);
    timeline
        .speed_range(t(3.0), t(5.0), Speed::from_factor(2.0), None, Some(&[0]))
        .unwrap();
    assert_eq!(timeline.camera, original);
    let id = timeline.tracks[0].clips[0].id;
    timeline.ripple_delete_clips(&[id]).unwrap();
    assert_eq!(timeline.camera, original);
}

#[test]
fn failed_global_time_edit_leaves_camera_and_content_unchanged() {
    let mut timeline = timeline(Easing::EaseOut);
    let before = timeline.clone();
    assert!(timeline.delete_range(t(5.0), t(4.0), None, true).is_err());
    assert_eq!(timeline, before);
    assert!(timeline.freeze_frame(t(99.0), t(1.0)).is_err());
    assert_eq!(timeline, before);
}

#[test]
fn repeated_speed_roundtrips_bound_error_and_key_growth_for_every_easing() {
    for easing in Easing::ALL {
        let mut timeline = timeline(easing);
        // Include changing extent, and return to minimum extent after zooming out.
        let camera = timeline.camera.as_mut().unwrap();
        camera.view.keyframes.insert(
            1,
            Keyframe {
                time: t(5.0),
                value: CameraView {
                    center: [0.5; 2],
                    extent: 1.0,
                },
                easing,
            },
        );
        let original = camera.clone();
        for _ in 0..8 {
            timeline
                .speed_range(t(2.0), t(6.0), Speed::from_factor(2.0), None, None)
                .unwrap();
            timeline
                .speed_range(t(2.0), t(4.0), Speed::from_factor(0.5), None, None)
                .unwrap();
            reference(&timeline, &original, 0.0, 10.0, |now| now);
        }
        assert!(timeline.camera.as_ref().unwrap().view.keyframes.len() < 8192);
    }
}

#[test]
fn cuts_through_the_last_key_keep_the_left_limit_and_new_right_tail() {
    for easing in Easing::ALL {
        let original = camera(easing);
        let edited = original.delete_range(t(2.0), t(20.0)).unwrap();
        assert!(pixels(edited.at(t(2.0) - Time(1)), original.at(t(2.0) - Time(1))) < 0.2);
        assert_eq!(edited.at(t(2.0)), original.at(t(20.0)));
        assert_eq!(edited.at(t(200.0)), original.at(t(200.0)));
        let removed_all = original.delete_range(Time::ZERO, t(20.0)).unwrap();
        assert_eq!(removed_all.at(Time::ZERO), original.at(t(20.0)));
    }
}

#[test]
fn collapsed_hold_keys_keep_the_global_inverse_at_the_range_start() {
    let values = [0.1, 0.3, 0.6, 0.9].map(|x| CameraView {
        center: [x, 0.5],
        extent: 0.05,
    });
    let camera = CompositionCamera {
        view: Animatable {
            value: CameraView::default(),
            keyframes: [0, 1, 2, 10]
                .into_iter()
                .zip(values)
                .map(|(time, value)| Keyframe {
                    time: Time(time),
                    value,
                    easing: Easing::Hold,
                })
                .collect(),
        },
    };
    let shortened = camera.speed_range(Time::ZERO, Time(10), Time(1)).unwrap();
    assert_eq!(shortened.at(Time::ZERO), values[0]);
    assert_eq!(shortened.at(Time(1)), values[3]);
    shortened.validate().unwrap();
    assert_eq!(shortened.view.keyframes.len(), 2);
}

#[test]
fn hold_and_linear_collisions_follow_the_global_floor_clock_at_every_output_tick() {
    for easing in [Easing::Hold, Easing::Linear] {
        let camera = CompositionCamera {
            view: Animatable {
                value: CameraView::default(),
                keyframes: [(0, 0.2), (4, 0.3), (5, 0.4), (6, 0.5), (10, 0.6)]
                    .into_iter()
                    .map(|(time, x)| Keyframe {
                        time: Time(time),
                        value: CameraView {
                            center: [x, 0.5],
                            extent: 0.05,
                        },
                        easing,
                    })
                    .collect(),
            },
        };
        let mapped = camera.speed_range(Time::ZERO, Time(10), Time(4)).unwrap();
        for output in 0..=4 {
            assert_eq!(
                mapped.at(Time(output)),
                camera.at(Time(output * 10 / 4)),
                "{easing:?}, output {output}"
            );
        }
    }
}

#[test]
fn resizing_a_global_still_retimes_camera_once_and_shortening_removes_its_hold() {
    let mut timeline = timeline(Easing::EaseInOut);
    let original = timeline.camera.clone().unwrap();
    let stills = timeline.freeze_frame(t(3.0), t(2.0)).unwrap();
    timeline.set_still_length(stills[0], t(4.0)).unwrap();
    reference(&timeline, &original, 0.0, 14.0, |now| {
        if now < t(3.0) {
            now
        } else if now < t(7.0) {
            t(3.0)
        } else {
            now - t(4.0)
        }
    });
    timeline.set_still_length(stills[0], t(1.0)).unwrap();
    reference(&timeline, &original, 0.0, 11.0, |now| {
        if now < t(3.0) {
            now
        } else if now < t(4.0) {
            t(3.0)
        } else {
            now - t(1.0)
        }
    });
}

#[test]
fn camera_precision_limit_and_clock_overflow_fail_without_mutating_content() {
    let mut timeline = timeline(Easing::Linear);
    let camera = timeline.camera.as_mut().unwrap();
    camera.view.keyframes = (0..ct_model::camera::MAX_KEYS)
        .map(|n| Keyframe {
            time: Time(n as i64 * Time::from_millis(10).ticks()),
            value: CameraView {
                center: [if n % 2 == 0 { 0.4 } else { 0.6 }, 0.5],
                extent: 0.05,
            },
            easing: Easing::Linear,
        })
        .collect();
    let before = timeline.clone();
    assert_eq!(
        timeline.freeze_frame(t(1.005), t(1.0)),
        Err(ct_model::EditError::Camera(
            ct_model::camera::CameraError::PrecisionLimit
        ))
    );
    assert_eq!(timeline, before);
    assert!(
        timeline
            .camera
            .as_ref()
            .unwrap()
            .insert_time(Time(i64::MAX), Time(1))
            .is_err()
    );
    assert_eq!(timeline, before);
}

#[test]
fn editing_a_nested_timeline_uses_its_camera_clock_and_leaves_parent_camera_alone() {
    let mut parent = timeline(Easing::EaseOut);
    let parent_camera = parent.camera.clone();
    let child = timeline(Easing::EaseIn);
    let child_camera = child.camera.clone().unwrap();
    let id = parent
        .insert_clip(
            1,
            Clip::new(
                Time::ZERO,
                t(10.0),
                ClipSource::Group(Box::new(ct_model::Group::new(child))),
                Time::ZERO,
                Some(t(10.0)),
            ),
        )
        .unwrap();
    parent
        .at_path_mut(&[id])
        .unwrap()
        .delete_range(t(2.0), t(4.0), None, true)
        .unwrap();
    assert_eq!(parent.camera, parent_camera);
    reference(
        parent.at_path(&[id]).unwrap(),
        &child_camera,
        0.0,
        8.0,
        |now| if now < t(2.0) { now } else { now + t(2.0) },
    );
}
