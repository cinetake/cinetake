use super::*;
use crate::automation::protocol::I64;
use ct_model::{ClipSource, Easing, Keyframe, MediaId, Time, timed_layout};

fn corners() -> [ClipCornerPoint; 4] {
    [
        [-2_000_000, 3_000_000],
        [1_000_000, 0],
        [1_000_000, 1_000_000],
        [0, 1_000_000],
    ]
    .map(|[x, y]| ClipCornerPoint {
        x_ppm: I64(x),
        y_ppm: I64(y),
    })
}

fn fixture() -> (Timeline, ClipId) {
    let mut timeline = Timeline::with_tracks(2);
    let mut clip = Clip::new(
        Time(17),
        Time::from_millis(2000),
        ClipSource::Color([1, 2, 3, 255]),
        Time(7),
        None,
    );
    clip.transform.position.set_at(Time(33), [4.0, 8.0], true);
    clip.transform.crop.set_at(Time(17), [0.1; 4], true);
    clip.audio.volume.set_at(Time(29), 0.5, true);
    clip.transform.rotation.value = -0.0;
    let id = timeline.insert_clip(0, clip).unwrap();
    (timeline, id)
}

fn recipe(clip: &Clip) -> timed_layout::Recipe {
    let channels = timed_layout::Channels::capture(clip);
    timed_layout::Recipe {
        role: timed_layout::Role::Screen,
        sequence: timed_layout::Sequence {
            duration: clip.duration,
            segments: vec![timed_layout::Segment {
                start: Time::ZERO,
                preset: timed_layout::Preset::ScreenOnly,
                transition: Time::ZERO,
                easing: Easing::Linear,
            }],
            options: timed_layout::Options::default(),
        },
        local_start: Time::ZERO,
        baseline: channels.clone(),
        expected: channels,
        guard: timed_layout::Guard {
            source: timed_layout::Source {
                media: MediaId(7),
                video_stream: Some(0),
                audio_stream: None,
            },
            source_in: clip.source_in,
            source_len: clip.source_len,
            duration: clip.duration,
            speed: clip.speed,
            canvas: [640, 360],
            natural_size: [640, 360],
            rotation: clip.transform.rotation.clone(),
        },
    }
}

#[test]
fn static_pin_preserves_other_channels_refuses_authored_keys_layout_locks_and_accepts_literal_quads()
 {
    let (original, id) = fixture();
    let mut actual = original.clone();
    let mut expected = original.clone();
    expected.tracks[0].clips[0].transform.corner_pin = Some(CornerPin {
        points: corners().map(|point| {
            Animatable::constant([
                point.x_ppm.0 as f32 / 1_000_000.0,
                point.y_ppm.0 as f32 / 1_000_000.0,
            ])
        }),
    });
    set(&mut actual, id, corners()).unwrap();
    assert_eq!(actual, expected);
    set(&mut actual, id, corners()).unwrap();
    assert!(same(&actual, &expected));
    clear(&mut actual, id).unwrap();
    assert_eq!(actual, original);
    clear(&mut actual, id).unwrap();
    assert_eq!(actual, original);
    // Degenerate and crossed quads are still literal authored metadata.
    for values in [
        [ClipCornerPoint {
            x_ppm: I64(0),
            y_ppm: I64(0),
        }; 4],
        [
            [0, 0],
            [1_000_000, 1_000_000],
            [0, 1_000_000],
            [1_000_000, 0],
        ]
        .map(|[x, y]| ClipCornerPoint {
            x_ppm: I64(x),
            y_ppm: I64(y),
        }),
    ] {
        set(&mut actual, id, values).unwrap();
        let pin = actual.tracks[0].clips[0]
            .transform
            .corner_pin
            .as_ref()
            .unwrap();
        for (point, input) in pin.points.iter().zip(values) {
            assert!(point.keyframes.is_empty());
            assert_eq!(
                point.value,
                [
                    input.x_ppm.0 as f32 / 1_000_000.0,
                    input.y_ppm.0 as f32 / 1_000_000.0
                ]
            );
        }
    }
    let mut zeros = original.clone();
    let mut pin = CornerPin::default();
    pin.points[0].value = [-0.0; 2];
    zeros.tracks[0].clips[0].transform.corner_pin = Some(pin);
    let old = zeros.clone();
    let identity = [
        [0, 0],
        [1_000_000, 0],
        [1_000_000, 1_000_000],
        [0, 1_000_000],
    ]
    .map(|[x, y]| ClipCornerPoint {
        x_ppm: I64(x),
        y_ppm: I64(y),
    });
    set(&mut zeros, id, identity).unwrap();
    assert!(same(&zeros, &old));
    let mut bits = zeros.clone();
    bits.tracks[0].clips[0]
        .transform
        .corner_pin
        .as_mut()
        .unwrap()
        .points[0]
        .value = [0.0; 2];
    assert!(!same(&zeros, &bits));
    for corner in 0..4 {
        let mut animated = expected.clone();
        animated.tracks[0].clips[0]
            .transform
            .corner_pin
            .as_mut()
            .unwrap()
            .points[corner]
            .keyframes
            .push(Keyframe {
                time: Time(-9),
                value: [f32::NAN, f32::INFINITY],
                easing: Easing::Hold,
            });
        let before = format!("{:?}", animated);
        assert!(set(&mut animated, id, corners()).is_err());
        assert_eq!(format!("{:?}", animated), before);
        clear(&mut animated, id).unwrap();
        assert_eq!(animated, original);
    }
    let mut layout = expected.clone();
    layout.tracks[0].clips[0].timed_layout = Some(recipe(&layout.tracks[0].clips[0]));
    let before = layout.clone();
    assert!(set(&mut layout, id, corners()).is_err());
    assert!(clear(&mut layout, id).is_err());
    assert_eq!(layout, before);
    for clear_only in [false, true] {
        let mut locked = expected.clone();
        locked.tracks[0].locked = true;
        let before = locked.clone();
        let result = if clear_only {
            clear(&mut locked, id)
        } else {
            set(&mut locked, id, corners())
        };
        assert!(matches!(result, Err(EditError::Locked)));
        assert_eq!(locked, before);
        let mut missing = expected.clone();
        let result = if clear_only {
            clear(&mut missing, ClipId(u64::MAX))
        } else {
            set(&mut missing, ClipId(u64::MAX), corners())
        };
        assert!(matches!(result, Err(EditError::NotFound)));
        let mut duplicate = expected.clone();
        let copy = duplicate.tracks[0].clips[0].clone();
        duplicate.tracks[1].clips.push(copy);
        assert!(
            if clear_only {
                clear(&mut duplicate, id)
            } else {
                set(&mut duplicate, id, corners())
            }
            .is_err()
        );
        let mut audio = expected.clone();
        audio.tracks[0].clips[0].source = ClipSource::Media {
            media: MediaId(1),
            video_stream: None,
            audio_stream: Some(0),
        };
        assert!(
            if clear_only {
                clear(&mut audio, id)
            } else {
                set(&mut audio, id, corners())
            }
            .is_err()
        );
        assert!(
            if clear_only {
                clear(&mut audio, ClipId(0))
            } else {
                set(&mut audio, ClipId(0), corners())
            }
            .is_err()
        );
    }
    for bad in [-2_000_001, 3_000_001, i64::MIN, i64::MAX] {
        let mut values = corners();
        values[2].y_ppm = I64(bad);
        let mut unchanged = expected.clone();
        assert!(set(&mut unchanged, id, values).is_err());
        assert_eq!(unchanged, expected);
    }
}
