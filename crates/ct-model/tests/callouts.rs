use ct_model::annotation::{Annotation, ShapeKind};
use ct_model::callouts::{CalloutOptions, group_keys, keystroke_clips};
use ct_model::cursor::KeyPress;
use ct_model::sketch::Sketch;
use ct_model::{Clip, ClipSource, Speed, Time};

fn key(ms: i64, keys: &str) -> KeyPress {
    KeyPress {
        t: Time::from_millis(ms),
        keys: keys.into(),
    }
}

#[test]
fn close_keys_form_combinations_without_repeating_modifiers() {
    let groups = group_keys(
        &[
            key(1100, "Ctrl+S"),
            key(1000, "Ctrl"),
            key(2000, "A"),
            key(2050, "A"),
        ],
        CalloutOptions::default(),
    );
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].text, "Ctrl + S");
    assert_eq!(groups[0].start, Time::from_millis(1000));
    assert_eq!(groups[0].end, Time::from_millis(2000));
    assert_eq!(groups[1].text, "A");
}

#[test]
fn grouping_bounds_long_bursts_and_keeps_the_plus_key() {
    let groups = group_keys(
        &[
            key(0, "Ctrl++"),
            key(100, "A"),
            key(200, "B"),
            key(300, " "),
        ],
        CalloutOptions::default(),
    );
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].text, "Ctrl + + + A");
    assert_eq!(groups[1].text, "B");
    assert_eq!(groups[0].end, groups[1].start);
}

#[test]
fn sketch_follows_split_trim_ripple_and_range_speed() {
    let s = Time::from_seconds;
    let mut a = Annotation::shape(ShapeKind::Ellipse, [255; 4]);
    a.sketch = Some(Sketch::new(s(4.0)));
    let mut timeline = ct_model::Timeline::with_tracks(1);
    let id = timeline
        .insert_clip(
            0,
            Clip::new(
                s(0.0),
                s(8.0),
                ClipSource::Annotation(Box::new(a)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let right = timeline.split(&[id], s(2.0)).unwrap()[0];
    let progress = |timeline: &ct_model::Timeline, id, t| {
        let clip = timeline.clip(id).unwrap();
        let ClipSource::Annotation(a) = &clip.source else {
            unreachable!()
        };
        a.sketch.as_ref().unwrap().at(t - clip.start)
    };
    assert_eq!(progress(&timeline, right, s(2.0)), 0.5);
    timeline.trim_start(right, s(3.0)).unwrap();
    assert_eq!(progress(&timeline, right, s(3.0)), 0.75);
    timeline.ripple_delete_clips(&[id]).unwrap();
    assert_eq!(progress(&timeline, right, s(1.0)), 0.75);
    timeline
        .speed_range(s(1.0), s(6.0), Speed::from_factor(2.0), None, None)
        .unwrap();
    assert_eq!(progress(&timeline, right, s(1.5)), 1.0);
}

#[test]
fn freeze_frame_holds_sketch_progress_without_slowing_the_lead_in() {
    let s = Time::from_seconds;
    let mut timeline = ct_model::Timeline::with_tracks(2);
    timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                s(8.0),
                ClipSource::Media {
                    media: ct_model::MediaId(1),
                    video_stream: Some(0),
                    audio_stream: None,
                },
                Time::ZERO,
                Some(s(8.0)),
            ),
        )
        .unwrap();
    let mut annotation = Annotation::arrow([255; 4]);
    annotation.sketch = Some(Sketch::new(s(4.0)));
    let id = timeline
        .insert_clip(
            1,
            Clip::new(
                Time::ZERO,
                s(8.0),
                ClipSource::Annotation(Box::new(annotation)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    timeline.freeze_frame(s(1.0), s(2.0)).unwrap();
    let ClipSource::Annotation(a) = &timeline.clip(id).unwrap().source else {
        unreachable!()
    };
    let progress = a.sketch.as_ref().unwrap();
    for (time, expected) in [
        (0.5, 0.125),
        (1.0, 0.25),
        (2.0, 0.25),
        (3.0, 0.25),
        (4.0, 0.5),
        (6.0, 1.0),
    ] {
        assert!(
            (progress.at(s(time)) - expected).abs() < 1e-6,
            "time {time}"
        );
    }
}

#[test]
fn generated_callouts_follow_source_trim_and_speed_and_stay_editable() {
    let mut source = Clip::new(
        Time::from_seconds(10.0),
        Time::from_seconds(2.0),
        ClipSource::Color([0; 4]),
        Time::from_seconds(2.0),
        None,
    );
    source.speed = Speed::from_factor(2.0);
    let clips = keystroke_clips(
        &source,
        &[key(1900, "Old"), key(2500, "Ctrl+K"), key(6000, "Outside")],
        CalloutOptions::default(),
        [1920, 1080],
    );
    assert_eq!(clips.len(), 1);
    assert_eq!(clips[0].start, Time::from_seconds(10.25));
    assert!(clips[0].end() <= source.end());
    let ClipSource::Annotation(a) = &clips[0].source else {
        panic!("editable annotation")
    };
    assert_eq!(a.text.as_ref().unwrap().text, "Ctrl + K");
}

#[test]
fn sketch_progress_retimes_and_bakes_without_changing_old_annotations() {
    let mut a = Annotation::shape(ShapeKind::Ellipse, [255; 4]);
    assert!(!serde_json::to_string(&a).unwrap().contains("sketch"));
    a.sketch = Some(Sketch::new(Time::from_seconds(2.0)));
    assert_eq!(a.sketch.as_ref().unwrap().at(Time::from_seconds(1.0)), 0.5);
    a.map_times(|t| t / 2);
    assert_eq!(a.sketch.as_ref().unwrap().at(Time::from_seconds(0.5)), 0.5);
    let still = a.baked_at(Time::from_seconds(0.5));
    assert_eq!(still.sketch.unwrap().at(Time::from_seconds(10.0)), 0.5);
    let json = serde_json::to_string(&a).unwrap();
    assert_eq!(serde_json::from_str::<Annotation>(&json).unwrap(), a);
}
