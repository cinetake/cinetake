//! Read-only opt-in proof: the existing UI/model edit path is unchanged.
use super::*;

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}
fn fixture() -> (Timeline, ClipId) {
    let mut timeline = Timeline::with_tracks(1);
    let id = timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(4000),
                ClipSource::Media {
                    media: MediaId(1),
                    video_stream: Some(0),
                    audio_stream: Some(7),
                },
                ms(1000),
                Some(ms(20_000)),
            ),
        )
        .unwrap();
    timeline
        .clip_mut(id)
        .unwrap()
        .transform
        .scale
        .set_at(ms(1000), 2.0, true);
    timeline.captions.add(
        ms(500),
        ms(1000),
        "Caption phases follow the existing model".into(),
    );
    (timeline, id)
}

#[test]
fn checked_media_speed_proves_normal_model_result_and_refuses_uncertain_time_without_mutation() {
    let (timeline, id) = fixture();
    let before = timeline.clone();
    let speed = Speed::from_ppm(500_000);
    let grid = Some(FrameRate::new(25, 1));
    assert!(
        timeline
            .check_media_speed_representable(&[id], speed, grid)
            .is_ok()
    );
    assert_eq!(timeline, before);
    let mut result = timeline.clone();
    result.set_speed(&[id], speed, grid).unwrap();
    assert_eq!(result.clip(id).unwrap().duration, ms(8000));
    assert_eq!(
        result.clip(id).unwrap().transform.scale.keyframes[0].time,
        ms(2000)
    );
    for reason in 0..7 {
        let (mut timeline, id) = fixture();
        let mut grid = grid;
        match reason {
            0 => timeline.clip_mut(id).unwrap().start = Time::MAX,
            1 => timeline.clip_mut(id).unwrap().source_len = Some(Time::MAX),
            2 => timeline.clip_mut(id).unwrap().transform.scale.keyframes[0].time = Time::MAX,
            3 => {
                timeline
                    .insert_clip(
                        0,
                        Clip::new(
                            Time(i64::MAX - ms(1000).ticks()),
                            ms(500),
                            ClipSource::Color([1, 2, 3, 255]),
                            Time::ZERO,
                            None,
                        ),
                    )
                    .unwrap();
            }
            4 => grid = Some(FrameRate { num: 0, den: 1 }),
            5 => {
                timeline.clip_mut(id).unwrap().start = Time(i64::MAX - ms(10_000).ticks());
                grid = Some(FrameRate::new(u32::MAX, 1));
            }
            _ => {
                timeline.add_track(1);
                let mut clip = timeline.clip(id).unwrap().clone();
                clip.id = ClipId(0);
                clip.start = ms(4000);
                clip.duration = ms(1000);
                clip.source_in = Time::ZERO;
                let b = timeline.insert_clip(0, clip.clone()).unwrap();
                clip.id = ClipId(0);
                let c = timeline.insert_clip(1, clip).unwrap();
                let group = timeline.new_sync_group_id();
                timeline.clip_mut(b).unwrap().sync_group = Some(group);
                timeline.clip_mut(c).unwrap().sync_group = Some(group);
            }
        }
        let before = timeline.clone();
        assert!(
            timeline
                .check_media_speed_representable(&[id], speed, grid)
                .is_err(),
            "reason{reason}"
        );
        assert_eq!(
            timeline, before,
            "the proof has no data/history side effects"
        );
    }
}
