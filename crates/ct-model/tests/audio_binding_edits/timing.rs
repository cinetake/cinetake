use super::*;

#[test]
fn split_ripple_and_range_speed_preserve_the_same_local_track_reference() {
    for operation in 0..3 {
        let (mut timeline, audio, view) = pair();
        let expected = source(&timeline, view);
        for id in [audio, view] {
            let place = timeline.find(id).unwrap();
            timeline.tracks[place.track].clips[place.index].duration = s(4);
        }
        match operation {
            0 => {
                timeline.set_magnetic(1, true).unwrap();
                let right = timeline.split(&[view], s(2)).unwrap();
                assert_eq!(right.len(), 1);
                assert_eq!(timeline.clip(view).unwrap().duration, s(2));
                assert_eq!(timeline.clip(right[0]).unwrap().start, s(2));
                assert_eq!(source(&timeline, right[0]), expected);
            }
            1 => {
                timeline.delete_range(s(1), s(2), None, true).unwrap();
                assert_eq!(timeline.tracks[1].clips.len(), 2);
                assert_eq!(timeline.tracks[1].clips[1].start, s(1));
                assert_eq!(timeline.end(), s(3));
            }
            _ => {
                let range = timeline
                    .speed_range(s(1), s(3), ct_model::Speed::from_factor(2.0), None, None)
                    .unwrap();
                assert_eq!(range, (s(1), s(2)));
                assert_eq!(timeline.clip(view).unwrap().duration, s(3));
            }
        }
        for clip in &timeline.tracks[1].clips {
            assert_eq!(source(&timeline, clip.id), expected);
        }
        timeline.validate().unwrap();
    }
}

#[test]
fn changing_wrapper_speed_preserves_child_binding_and_source_ids() {
    let (mut timeline, audio, view) = pair();
    let expected = source(&timeline, view);
    let wrapper = timeline.group_clips(&[audio, view]).unwrap();
    let before = child(&timeline, wrapper).clone();
    timeline
        .set_speed(&[wrapper], ct_model::Speed::from_factor(2.0), None)
        .unwrap();
    assert_eq!(
        timeline.clip(wrapper).unwrap().duration,
        Time::from_millis(500)
    );
    assert_eq!(child(&timeline, wrapper), &before);
    assert_eq!(source(child(&timeline, wrapper), view), expected);
    timeline.validate().unwrap();
}
