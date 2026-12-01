use ct_model::{Clip, ClipSource, Easing, Speed, Time, Timeline, Transform};
use serde_json::json;

fn s(value: f64) -> Time {
    Time::from_seconds(value)
}

fn animated(easing: Easing) -> Transform {
    serde_json::from_value(json!({
        "crop": {
            "value": [0.0, 0.0, 0.0, 0.0],
            "keyframes": [
                {"time": s(0.0), "value": [0.0, 0.0, 0.0, 0.0], "easing": easing},
                {"time": s(4.0), "value": [0.4, 0.2, 0.1, 0.1], "easing": "Linear"}
            ]
        }
    }))
    .expect("animated crop is accepted")
}

fn sample(transform: &Transform, at: Time) -> [f32; 4] {
    let value = serde_json::to_value(transform.baked_at(at)).unwrap();
    serde_json::from_value(value["crop"].clone()).expect("a baked crop uses the legacy array")
}

fn near(a: [f32; 4], b: [f32; 4]) {
    for (a, b) in a.into_iter().zip(b) {
        assert!((a - b).abs() < 1e-5, "{a} != {b}");
    }
}

#[test]
fn static_crop_keeps_the_legacy_json_shape() {
    let crop = [0.1, 0.2, 0.3, 0.0];
    let transform: Transform = serde_json::from_value(json!({"crop": crop})).unwrap();
    assert_eq!(
        serde_json::to_value(&transform).unwrap()["crop"],
        json!(crop)
    );
    near(sample(&transform, s(3.0)), crop);
}

#[test]
fn animated_crop_uses_shared_easing_and_bakes_to_one_static_rectangle() {
    for easing in Easing::ALL {
        let transform = animated(easing);
        for step in 0..=16 {
            let progress = easing.apply(step as f32 / 16.0);
            let expected = if step == 16 {
                [0.4, 0.2, 0.1, 0.1]
            } else {
                [0.4, 0.2, 0.1, 0.1].map(|value| value * progress)
            };
            near(sample(&transform, s(step as f64 / 4.0)), expected);
        }
        let json = serde_json::to_value(&transform).unwrap();
        assert!(json["crop"]["keyframes"].is_array());
        assert_eq!(
            serde_json::from_value::<Transform>(json).unwrap(),
            transform
        );
    }
}

#[test]
fn split_trim_and_speed_keep_crop_on_the_source_picture() {
    let mut timeline = Timeline::with_tracks(1);
    let mut clip = Clip::new(
        s(2.0),
        s(4.0),
        ClipSource::Media {
            media: ct_model::MediaId(1),
            video_stream: Some(0),
            audio_stream: None,
        },
        s(1.0),
        Some(s(20.0)),
    );
    clip.transform = animated(Easing::EaseInOut);
    let old = clip.clone();
    let id = timeline.insert_clip(0, clip).unwrap();
    let right = timeline.split(&[id], s(3.0)).unwrap()[0];
    let right_clip = timeline.clip(right).unwrap();
    near(
        sample(&right_clip.transform, s(1.0)),
        sample(&old.transform, s(2.0)),
    );
    timeline
        .set_speed(&[right], Speed::from_factor(2.0), None)
        .unwrap();
    let right_clip = timeline.clip(right).unwrap();
    near(
        sample(&right_clip.transform, s(0.5)),
        sample(&old.transform, s(2.0)),
    );
    timeline.trim_start(right, s(3.25)).unwrap();
    near(
        sample(&timeline.clip(right).unwrap().transform, s(0.25)),
        sample(&old.transform, s(2.0)),
    );
}

fn fixture(source: ClipSource) -> (Timeline, ct_model::ClipId, Transform) {
    let mut timeline = Timeline::with_tracks(2);
    let mut clip = Clip::new(Time::ZERO, s(4.0), source, Time::ZERO, Some(s(20.0)));
    clip.transform = animated(Easing::Linear);
    let original = clip.transform.clone();
    let id = timeline.insert_clip(0, clip).unwrap();
    (timeline, id, original)
}

fn media() -> ClipSource {
    ClipSource::Media {
        media: ct_model::MediaId(1),
        video_stream: Some(0),
        audio_stream: None,
    }
}

#[test]
fn freeze_hold_and_ripple_keep_the_sampled_crop_and_resume_its_clock() {
    let (mut timeline, _, original) = fixture(media());
    let stills = timeline.freeze_frame(s(2.0), s(1.0)).unwrap();
    let still = timeline.clip(stills[0]).unwrap();
    near(sample(&still.transform, s(0.25)), sample(&original, s(2.0)));
    near(sample(&still.transform, s(0.75)), sample(&original, s(2.0)));
    let tail = timeline.tracks[0].clip_at(s(3.5)).unwrap();
    near(
        sample(&tail.transform, s(3.5) - tail.start),
        sample(&original, s(2.5)),
    );
    let tail_id = tail.id;
    let frame = ct_model::FrameRate::FPS_30.frame_duration();
    let expected = sample(&tail.transform, tail.duration - frame);
    let held = timeline
        .hold_frame(
            tail_id,
            ct_model::Edge::End,
            s(1.0),
            ct_model::FrameRate::FPS_30,
        )
        .unwrap();
    near(
        sample(&timeline.clip(held).unwrap().transform, s(0.5)),
        expected,
    );
    timeline.delete_range(s(2.0), s(3.0), None, true).unwrap();
    let tail = timeline.tracks[0].clip_at(s(2.5)).unwrap();
    near(
        sample(&tail.transform, s(2.5) - tail.start),
        sample(&original, s(2.5)),
    );
}

#[test]
fn static_crop_clock_is_held_and_range_speed_keeps_both_sides() {
    let (mut timeline, _, _) = fixture(media());
    let mut overlay = Clip::new(
        Time::ZERO,
        s(4.0),
        ClipSource::Color([255; 4]),
        Time::ZERO,
        None,
    );
    overlay.transform = animated(Easing::Linear);
    let original = overlay.transform.clone();
    let id = timeline.insert_clip(1, overlay).unwrap();
    timeline.freeze_frame(s(1.0), s(1.0)).unwrap();
    let changed = &timeline.clip(id).unwrap().transform;
    for (before, after) in [(0.5, 0.5), (1.0, 1.5), (2.0, 3.0)] {
        near(sample(changed, s(after)), sample(&original, s(before)));
    }
    let (mut timeline, id, original) = fixture(ClipSource::Color([255; 4]));
    timeline
        .speed_range(s(1.0), s(3.0), Speed::from_factor(2.0), None, None)
        .unwrap();
    for (before, after) in [(0.5, 0.5), (1.5, 1.25), (2.0, 1.5), (3.5, 2.5)] {
        near(
            sample(&timeline.clip(id).unwrap().transform, s(after)),
            sample(&original, s(before)),
        );
    }
}

#[test]
fn group_retime_ungroup_copy_and_magnetic_moves_keep_child_crop() {
    let (mut timeline, id, original) = fixture(media());
    let group = timeline.group_clips(&[id]).unwrap();
    timeline
        .set_speed(&[group], Speed::from_factor(2.0), None)
        .unwrap();
    let flattened = timeline.ungroup_clip(group).unwrap()[0];
    near(
        sample(&timeline.clip(flattened).unwrap().transform, s(0.5)),
        sample(&original, s(1.0)),
    );
    let content = timeline.copy_clips(&[flattened]);
    let copied = timeline.paste(&content, s(4.0), 0).unwrap()[0];
    let before = timeline.clip(copied).unwrap().transform.clone();
    timeline.set_magnetic(0, true).unwrap();
    assert_eq!(timeline.clip(copied).unwrap().transform, before);
    let group = timeline.group_clips(&[copied]).unwrap();
    let at = timeline.find(group).unwrap();
    timeline.tracks[at.track].clips[at.index].transform = animated(Easing::Linear);
    let before = timeline.clone();
    assert!(timeline.ungroup_clip(group).is_err());
    assert_eq!(
        timeline, before,
        "composite crop cannot be flattened without changing pixels"
    );
}

#[test]
fn eased_range_boundaries_keep_crop_edges_below_a_pixel_with_bounded_keys() {
    for easing in Easing::ALL {
        let (mut timeline, id, _) = fixture(ClipSource::Color([255; 4]));
        let old = animated(easing);
        timeline.tracks[0].clips[0].transform = old.clone();
        timeline
            .speed_range(s(0.75), s(2.75), Speed::from_factor(2.0), None, None)
            .unwrap();
        let changed = &timeline.clip(id).unwrap().transform;
        for step in 0..=600 {
            let after = step as f64 / 200.0;
            let before = if after < 0.75 {
                after
            } else if after < 1.75 {
                0.75 + (after - 0.75) * 2.0
            } else {
                after + 1.0
            };
            near(sample(changed, s(after)), sample(&old, s(before)));
        }
        assert!(
            changed.crop.keyframes.len() < 1024,
            "{easing:?}: unbounded subdivision"
        );
    }
}

#[test]
fn new_invalid_animation_is_rejected_without_rejecting_legacy_static_crop() {
    let legacy_crop = [0.7_f32, 0.0, 0.7, 0.0];
    let legacy: Transform = serde_json::from_value(json!({"crop": legacy_crop})).unwrap();
    assert_eq!(
        serde_json::to_value(legacy).unwrap()["crop"],
        serde_json::to_value(legacy_crop).unwrap()
    );
    for bad in [
        [0.7, 0.0, 0.7, 0.0],
        [-0.1, 0.0, 0.0, 0.0],
        [0.0, 0.6, 0.0, 0.6],
        [f32::NAN, 0.0, 0.0, 0.0],
    ] {
        let mut value = animated(Easing::Linear);
        value.crop.keyframes[0].value = bad;
        assert!(serde_json::to_string(&value).is_err());
        let (mut timeline, _, _) = fixture(media());
        timeline.tracks[0].clips[0].transform = value;
        assert!(timeline.validate().is_err());
        assert!(
            serde_json::from_value::<Transform>(
                json!({"crop":{"value":[0.0,0.0,0.0,0.0], "keyframes":[{"time":0,"value":bad}]}})
            )
            .is_err()
        );
    }
    let mut value = serde_json::to_value(animated(Easing::Linear)).unwrap();
    value["crop"]["keyframes"][1]["time"] = json!(0);
    assert!(serde_json::from_value::<Transform>(value).is_err());
}

#[test]
fn timing_edits_do_not_enable_crop_animation_on_legacy_static_clips() {
    let (mut timeline, id, _) = fixture(ClipSource::Color([255; 4]));
    timeline.tracks[0].clips[0].transform.crop =
        ct_model::Animatable::constant([0.1, 0.0, 0.0, 0.0]);
    timeline
        .speed_range(s(1.0), s(3.0), Speed::from_factor(2.0), None, None)
        .unwrap();
    assert!(!timeline.clip(id).unwrap().transform.crop.is_animated());
    let (mut timeline, _, _) = fixture(media());
    let mut overlay = Clip::new(
        Time::ZERO,
        s(4.0),
        ClipSource::Color([255; 4]),
        Time::ZERO,
        None,
    );
    overlay.transform.crop.value = [0.1, 0.0, 0.0, 0.0];
    let id = timeline.insert_clip(1, overlay).unwrap();
    timeline.freeze_frame(s(1.0), s(1.0)).unwrap();
    assert!(!timeline.clip(id).unwrap().transform.crop.is_animated());
}
