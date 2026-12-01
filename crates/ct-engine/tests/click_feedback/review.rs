use super::*;

fn wrap(project: &mut Project) {
    let timeline = std::mem::replace(&mut project.timeline, ct_model::Timeline::with_tracks(1));
    let wrapper = Clip::new(
        Time::ZERO,
        t(1.0),
        ClipSource::Group(Box::new(Group::new(timeline))),
        Time::ZERO,
        Some(t(1.0)),
    );
    project.timeline.insert_clip(0, wrapper).unwrap();
}

fn child(clip: &mut Clip) -> &mut ct_model::Timeline {
    let ClipSource::Group(group) = &mut clip.source else {
        panic!("expected a group");
    };
    &mut group.timeline
}

#[test]
fn split_at_each_press_and_one_sample_either_side_owns_each_event_once() {
    let project = project("review-cut-boundaries");
    let expected = audio(&project, 0.0, 1.0, 241);
    assert!(energy(&expected, 0.25, 0.29) > 0.001);
    assert!(energy(&expected, 0.65, 0.69) > 0.001);
    for press in [t(0.25), t(0.65)] {
        for samples in [-1, 0, 1] {
            let mut split = project.clone();
            let id = split.timeline.tracks[0].clips[0].id;
            let cut = press + Time::from_samples(samples, RATE);
            split.timeline.split(&[id], cut).unwrap();
            assert!(
                difference(&expected, &audio(&split, 0.0, 1.0, 313)) < 1e-6,
                "press {press:?}, cut offset {samples}: no missing, doubled or truncated sound"
            );
        }
    }
    std::fs::remove_file(project.media[0].cursor.as_ref().unwrap()).unwrap();
}

#[test]
fn every_ancestor_gain_and_mute_applies_while_hidden_groups_remain_audible() {
    let mut project = project("review-ancestor-gains");
    let dry = audio(&project, 0.0, 1.0, 241);
    assert!(energy(&dry, 0.25, 0.29) > 0.001);
    project.timeline.tracks[0].volume = 0.5;
    project.timeline.tracks[0].clips[0].audio.volume.value = 0.8;
    project.timeline.tracks[0].hidden = true;
    wrap(&mut project);
    project.timeline.tracks[0].volume = 0.4;
    project.timeline.tracks[0].clips[0].audio.volume.value = 0.75;
    project.timeline.tracks[0].hidden = true;
    wrap(&mut project);
    project.timeline.tracks[0].volume = 0.25;
    project.timeline.tracks[0].clips[0].audio.volume.value = 0.6;
    project.timeline.tracks[0].hidden = true;
    let gain = 0.5 * 0.8 * 0.4 * 0.75 * 0.25 * 0.6;
    let expected: Vec<_> = dry.iter().map(|value| value * gain).collect();
    assert!(difference(&expected, &audio(&project, 0.0, 1.0, 313)) < 1e-6);
    for depth in 0..3 {
        let mut muted = project.clone();
        let mut timeline = &mut muted.timeline;
        for _ in 0..depth {
            timeline = child(&mut timeline.tracks[0].clips[0]);
        }
        timeline.tracks[0].muted = true;
        assert!(
            audio(&muted, 0.0, 1.0, 313)
                .iter()
                .all(|value| *value == 0.0),
            "a muted track at ancestor depth {depth} silences generated feedback"
        );
    }
    std::fs::remove_file(project.media[0].cursor.as_ref().unwrap()).unwrap();
}

#[test]
fn envelopes_and_fades_sample_each_ancestor_local_clock_at_output_time() {
    let mut project = project("review-ancestor-fades");
    wrap(&mut project);
    let wrapper = &mut project.timeline.tracks[0].clips[0];
    wrapper.start = t(0.1);
    wrapper.duration = t(0.5);
    wrapper.speed = Speed::from_factor(2.0);
    let dry = audio(&project, 0.0, 0.7, 241);
    assert!(energy(&dry, 0.225, 0.25) > 0.001);
    project.timeline.tracks[0].volume = 0.8;
    let wrapper = &mut project.timeline.tracks[0].clips[0];
    wrapper.audio.fade_in = t(0.25);
    wrapper.audio.fade_out = t(0.25);
    wrapper.audio.volume.set_at(Time::ZERO, 0.5, true);
    wrapper.audio.volume.set_at(t(0.5), 1.0, true);
    wrapper.audio.volume.keyframes[0].easing = ct_model::Easing::Linear;
    let timeline = child(wrapper);
    timeline.tracks[0].volume = 0.6;
    let leaf = &mut timeline.tracks[0].clips[0];
    leaf.audio.fade_in = t(0.5);
    leaf.audio.fade_out = t(0.5);
    leaf.audio.volume.set_at(Time::ZERO, 0.2, true);
    leaf.audio.volume.set_at(t(1.0), 0.8, true);
    leaf.audio.volume.keyframes[0].easing = ct_model::Easing::Linear;
    let expected: Vec<_> = dry
        .iter()
        .enumerate()
        .map(|(sample, value)| {
            let local = (sample / 2) as f64 / RATE as f64 - 0.1;
            let child_local = local * 2.0;
            let fade = |local: f64, duration: f64| {
                let progress = (local.min(duration - local) / (duration / 2.0)).clamp(0.0, 1.0);
                (progress * std::f64::consts::FRAC_PI_2).sin()
            };
            let gain = 0.8
                * 0.6
                * (0.5 + local)
                * (0.2 + 0.6 * child_local)
                * fade(local, 0.5)
                * fade(child_local, 1.0);
            value * gain as f32
        })
        .collect();
    assert!(
        difference(&expected, &audio(&project, 0.0, 0.7, 313)) < 1e-6,
        "fades and envelopes follow their own clocks; the click tone stays in output time"
    );
    std::fs::remove_file(project.media[0].cursor.as_ref().unwrap()).unwrap();
}
