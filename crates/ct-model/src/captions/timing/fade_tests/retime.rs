use super::*;

#[test]
fn ripple_join_survives_a_second_two_times_range_speed_edit() {
    let mut tl = Timeline::with_tracks(1);
    tl.insert_clip(0, media(0, 1000)).unwrap();
    tl.captions = cue(0, 1000);
    tl.delete_range(ms(50), ms(125), None, true).unwrap();
    let cut = tl.captions.cues[0].clone();
    tl.speed_range(Time::ZERO, ms(925), Speed::from_factor(2.0), None, None)
        .unwrap();
    let result = &tl.captions.cues[0];
    for t in [ms(5), ms(20), ms(25) - Time(1), ms(25), ms(50), ms(450)] {
        near(opacity(result, t), opacity(&cut, t * 2));
    }
    near(opacity(result, ms(20)), 0.2);
    near(opacity(result, ms(25)), 0.625);
    tl.validate().unwrap();
}

#[test]
fn packed_gap_join_survives_a_second_two_times_range_speed_edit() {
    let mut tl = Timeline::with_tracks(1);
    tl.insert_clip(0, media(0, 100)).unwrap();
    tl.insert_clip(0, media(200, 200)).unwrap();
    tl.captions = cue(0, 400);
    linear(&mut tl.captions);
    tl.set_magnetic(0, true).unwrap();
    let packed = tl.captions.cues[0].clone();
    tl.speed_range(Time::ZERO, ms(300), Speed::from_factor(2.0), None, None)
        .unwrap();
    let result = &tl.captions.cues[0];
    for t in [ms(20), ms(50) - Time(1), ms(50), ms(100)] {
        near(opacity(result, t), opacity(&packed, t * 2));
    }
    near(opacity(result, ms(20)), 0.1);
    near(opacity(result, ms(50)), 0.5);
    tl.validate().unwrap();
}

#[test]
fn continuous_hold_and_ordinary_entry_keep_their_shape_after_speed() {
    let mut tl = Timeline::with_tracks(1);
    tl.insert_clip(0, media(0, 1000)).unwrap();
    tl.captions = cue(0, 1000);
    tl.freeze_frame(ms(100), ms(400)).unwrap();
    let held = tl.captions.cues[0].clone();
    tl.speed_range(Time::ZERO, ms(1400), Speed::from_factor(2.0), None, None)
        .unwrap();
    for t in [ms(20), ms(50), ms(150), ms(250), ms(275), ms(675)] {
        near(opacity(&tl.captions.cues[0], t), opacity(&held, t * 2));
    }
    tl.validate().unwrap();
}

#[test]
fn collapsed_hold_guard_samples_source_phase_instead_of_shifting_the_old_value() {
    let mut track = cue(0, 1000);
    track.cues[0].fade = Some(CaptionFade {
        opacity: Animatable {
            value: 0.0,
            keyframes: vec![
                Keyframe {
                    time: Time(0),
                    value: 0.0,
                    easing: Easing::Linear,
                },
                Keyframe {
                    time: Time(3),
                    value: 0.6,
                    easing: Easing::Hold,
                },
                Keyframe {
                    time: Time(4),
                    value: 0.9,
                    easing: Easing::Linear,
                },
                Keyframe {
                    time: Time(8),
                    value: 1.0,
                    easing: Easing::Linear,
                },
            ],
        },
    });
    track.map_times(|time| Time((-(-i128::from(time.ticks())).div_euclid(2)) as i64));
    near(opacity(&track.cues[0], Time(1)), 0.4);
    near(opacity(&track.cues[0], Time(2)), 0.9);
    near(opacity(&track.cues[0], Time(3)), 0.95);
    track.validate().unwrap();
}

#[test]
fn several_collapsed_boundaries_keep_the_latest_right_phase() {
    let mut track = cue(0, 1000);
    track.cues[0].fade = Some(CaptionFade {
        opacity: Animatable {
            value: 0.0,
            keyframes: vec![
                Keyframe {
                    time: Time(0),
                    value: 0.0,
                    easing: Easing::Linear,
                },
                Keyframe {
                    time: Time(3),
                    value: 0.3,
                    easing: Easing::Hold,
                },
                Keyframe {
                    time: Time(4),
                    value: 0.7,
                    easing: Easing::Hold,
                },
                Keyframe {
                    time: Time(5),
                    value: 0.2,
                    easing: Easing::Linear,
                },
                Keyframe {
                    time: Time(10),
                    value: 1.0,
                    easing: Easing::Linear,
                },
            ],
        },
    });
    track.map_times(|time| Time((-(-i128::from(time.ticks())).div_euclid(10)) as i64));
    near(opacity(&track.cues[0], Time::ZERO), 0.0);
    near(opacity(&track.cues[0], Time(1)), 1.0);
    track.validate().unwrap();
}

#[test]
fn collision_search_stays_inside_retained_source_keys() {
    let mut track = cue(0, 1000);
    track.cues[0].fade = Some(CaptionFade {
        opacity: Animatable {
            value: 0.0,
            keyframes: vec![
                Keyframe {
                    time: Time(10),
                    value: 0.0,
                    easing: Easing::Linear,
                },
                Keyframe {
                    time: Time(13),
                    value: 0.6,
                    easing: Easing::Hold,
                },
                Keyframe {
                    time: Time(14),
                    value: 0.9,
                    easing: Easing::Linear,
                },
                Keyframe {
                    time: Time(18),
                    value: 1.0,
                    easing: Easing::Linear,
                },
            ],
        },
    });
    // Valid for every actual endpoint/key; probing an unrelated Time::MIN is
    // outside the mapper contract and would overflow this checked subtraction.
    track.map_times(|time| Time((time.ticks().checked_sub(10).expect("retained time") + 1) / 2));
    near(opacity(&track.cues[0], Time(1)), 0.4);
    near(opacity(&track.cues[0], Time(2)), 0.9);
    track.validate().unwrap();
}
