use super::*;
use crate::animation::Animatable;

fn s(seconds: f64) -> Time {
    Time::from_seconds(seconds)
}

fn media_clip(start: f64, duration: f64, source_in: f64, source_len: f64) -> Clip {
    Clip {
        id: ClipId(0),
        start: s(start),
        duration: s(duration),
        source: ClipSource::Media {
            media: MediaId(1),
            video_stream: Some(0),
            audio_stream: Some(1),
        },
        source_in: s(source_in),
        source_len: Some(s(source_len)),
        speed: Default::default(),
        link: None,
        sync_group: None,
        edit_link: None,
        auto_sync_disabled: false,
        name: None,
        markers: Vec::new(),
        timed_layout: None,
        transform: Default::default(),
        audio: Default::default(),
        transitions: Default::default(),
        cursor: Default::default(),
        effects: Default::default(),
    }
}

fn still(start: f64, duration: f64) -> Clip {
    Clip {
        id: ClipId(0),
        start: s(start),
        duration: s(duration),
        source: ClipSource::Color([255, 0, 0, 255]),
        source_in: Time::ZERO,
        source_len: None,
        speed: Default::default(),
        link: None,
        sync_group: None,
        edit_link: None,
        auto_sync_disabled: false,
        name: None,
        markers: Vec::new(),
        timed_layout: None,
        transform: Default::default(),
        audio: Default::default(),
        transitions: Default::default(),
        cursor: Default::default(),
        effects: Default::default(),
    }
}

/// (start, end) pairs of a track in seconds.
fn layout(tl: &Timeline, track: usize) -> Vec<(f64, f64)> {
    tl.tracks[track]
        .clips
        .iter()
        .map(|c| (c.start.as_seconds(), c.end().as_seconds()))
        .collect()
}

fn check(tl: &Timeline) {
    tl.validate().unwrap();
}

#[test]
fn slowing_a_clip_preserves_large_source_capacity_and_refuses_to_overrun_a_later_track_edge() {
    let mut tl = Timeline::with_tracks(2);
    let mut media = media_clip(0.0, 1.0, 0.0, 5.0);
    media.source_len = Some(Time::MAX);
    let first = tl.insert_clip(0, media.clone()).unwrap();
    let second = tl.insert_clip(1, media).unwrap();
    let mut tail = still(0.0, 1.0);
    tail.start = Time::MAX - tail.duration;
    tl.insert_clip(1, tail).unwrap();
    let before = tl.clone();
    assert_eq!(
        tl.set_speed(&[first, second], Speed::MIN, None),
        Err(EditError::InvalidTime)
    );
    assert_eq!(tl, before);
    tl.set_speed(&[first], Speed::MIN, Some(FrameRate::new(29, 1)))
        .unwrap();
    assert_eq!(tl.clip(first).unwrap().duration, s(10.0));
}

#[test]
fn remapping_duplicate_saved_track_numbers_gives_each_row_a_fresh_id_and_keeps_the_mask_unresolved()
{
    let mut tl = Timeline::with_tracks(3);
    let ambiguous = tl.tracks[1].id;
    tl.tracks[2].id = ambiguous;
    let mut color = still(0.0, 1.0);
    color.effects.matte = Some(crate::matte::Matte {
        source: crate::matte::MatteSource::Track(ambiguous),
        mode: Default::default(),
    });
    tl.insert_clip(0, color).unwrap();
    tl.remap_ids();
    let rows: std::collections::HashSet<_> = tl.tracks.iter().map(|track| track.id).collect();
    assert_eq!(rows.len(), 3);
    assert!(!rows.contains(&ambiguous));
    assert_eq!(
        tl.tracks[0].clips[0].effects.matte.unwrap().source,
        crate::matte::MatteSource::Track(ambiguous)
    );
}

#[test]
fn insert_rejects_overlap_and_keeps_order() {
    let mut tl = Timeline::with_tracks(2);
    tl.insert_clip(0, still(5.0, 2.0)).unwrap();
    tl.insert_clip(0, still(0.0, 2.0)).unwrap();
    assert_eq!(tl.insert_clip(0, still(1.0, 2.0)), Err(EditError::Overlap));
    assert_eq!(layout(&tl, 0), vec![(0.0, 2.0), (5.0, 7.0)]);
    assert_eq!(tl.end(), s(7.0));
    check(&tl);
}

#[test]
fn insert_respects_source_length_and_locks() {
    let mut tl = Timeline::with_tracks(1);
    assert_eq!(
        tl.insert_clip(0, media_clip(0.0, 11.0, 0.0, 10.0)),
        Err(EditError::SourceTooShort)
    );
    assert_eq!(
        tl.insert_clip(0, media_clip(0.0, 9.5, 1.0, 10.0)),
        Err(EditError::SourceTooShort)
    );
    tl.tracks[0].locked = true;
    assert_eq!(tl.insert_clip(0, still(0.0, 1.0)), Err(EditError::Locked));
}

#[test]
fn magnetic_track_inserts_and_closes_gaps() {
    let mut tl = Timeline::with_tracks(1);
    tl.insert_clip(0, still(0.0, 2.0)).unwrap();
    tl.insert_clip(0, still(10.0, 3.0)).unwrap();
    tl.set_magnetic(0, true).unwrap();
    assert_eq!(layout(&tl, 0), vec![(0.0, 2.0), (2.0, 5.0)]);
    // Dropping near the start inserts before the first clip and pushes the rest.
    tl.insert_clip(0, still(0.5, 1.0)).unwrap();
    assert_eq!(layout(&tl, 0), vec![(0.0, 1.0), (1.0, 3.0), (3.0, 6.0)]);
    let first = tl.tracks[0].clips[0].id;
    tl.delete_clips(&[first]).unwrap();
    assert_eq!(layout(&tl, 0), vec![(0.0, 2.0), (2.0, 5.0)]);
    check(&tl);
}

#[test]
fn ripple_delete_shifts_only_the_same_track() {
    let mut tl = Timeline::with_tracks(2);
    let a = tl.insert_clip(0, still(0.0, 2.0)).unwrap();
    tl.insert_clip(0, still(3.0, 2.0)).unwrap();
    tl.insert_clip(1, still(4.0, 1.0)).unwrap();
    tl.ripple_delete_clips(&[a]).unwrap();
    assert_eq!(layout(&tl, 0), vec![(1.0, 3.0)]);
    assert_eq!(layout(&tl, 1), vec![(4.0, 5.0)]);
    check(&tl);
}

#[test]
fn delete_leaves_gap() {
    let mut tl = Timeline::with_tracks(1);
    let a = tl.insert_clip(0, still(0.0, 2.0)).unwrap();
    tl.insert_clip(0, still(3.0, 2.0)).unwrap();
    let removed = tl.delete_clips(&[a]).unwrap();
    assert_eq!(removed.len(), 1);
    assert_eq!(layout(&tl, 0), vec![(3.0, 5.0)]);
    assert_eq!(tl.delete_clips(&[a]), Err(EditError::NotFound));
}

#[test]
fn move_within_and_across_tracks() {
    let mut tl = Timeline::with_tracks(2);
    let a = tl.insert_clip(0, still(0.0, 2.0)).unwrap();
    let b = tl.insert_clip(0, still(5.0, 2.0)).unwrap();
    // Would overlap b.
    assert_eq!(tl.move_clips(&[a], s(4.0), 0), Err(EditError::Overlap));
    // Negative time is rejected.
    assert_eq!(tl.move_clips(&[b], s(-6.0), 0), Err(EditError::InvalidTime));
    // Moving both together keeps their spacing and may pass through each other's spots.
    tl.move_clips(&[a, b], s(1.0), 0).unwrap();
    assert_eq!(layout(&tl, 0), vec![(1.0, 3.0), (6.0, 8.0)]);
    tl.move_clips(&[b], s(-6.0), 1).unwrap();
    assert_eq!(layout(&tl, 0), vec![(1.0, 3.0)]);
    assert_eq!(layout(&tl, 1), vec![(0.0, 2.0)]);
    assert_eq!(
        tl.move_clips(&[b], Time::ZERO, 1),
        Err(EditError::NotFound),
        "no track above"
    );
    check(&tl);
}

#[test]
fn moved_clips_must_not_collide_with_each_other() {
    let mut tl = Timeline::with_tracks(2);
    let a = tl.insert_clip(0, still(0.0, 2.0)).unwrap();
    let b = tl.insert_clip(1, still(0.0, 2.0)).unwrap();
    // a goes up onto b's track while b stays: overlap.
    assert_eq!(tl.move_clips(&[a], Time::ZERO, 1), Err(EditError::Overlap));
    // Moving both up by one would push b off the top.
    assert_eq!(
        tl.move_clips(&[a, b], Time::ZERO, 1),
        Err(EditError::NotFound)
    );
    tl.add_track(2);
    tl.move_clips(&[a, b], Time::ZERO, 1).unwrap();
    assert!(tl.tracks[0].clips.is_empty());
    check(&tl);
}

#[test]
fn trimming_respects_source_and_neighbours() {
    let mut tl = Timeline::with_tracks(1);
    tl.insert_clip(0, still(0.0, 2.0)).unwrap();
    // Source 0..10 s, clip shows source 2..6 at timeline 4..8.
    let c = tl.insert_clip(0, media_clip(4.0, 4.0, 2.0, 10.0)).unwrap();
    tl.insert_clip(0, still(9.0, 1.0)).unwrap();

    // Extending the start is limited by the source in point (2 s) -> start 2.0.
    assert_eq!(tl.trim_start(c, s(0.5)).unwrap(), s(2.0));
    let clip = tl.clip(c).unwrap();
    assert_eq!(
        (clip.start, clip.source_in, clip.end()),
        (s(2.0), Time::ZERO, s(8.0))
    );

    // Extending the end is limited by the next clip at 9 s.
    assert_eq!(tl.trim_end(c, s(20.0)).unwrap(), s(9.0));
    // Shrinking works; source_in follows the start edge.
    assert_eq!(tl.trim_start(c, s(3.0)).unwrap(), s(3.0));
    assert_eq!(tl.clip(c).unwrap().source_in, s(1.0));
    // Never shorter than the minimum duration.
    let end = tl.trim_end(c, Time::ZERO).unwrap();
    assert_eq!(end, s(3.0) + MIN_CLIP_DURATION);
    check(&tl);
}

#[test]
fn start_trims_on_magnetic_tracks_keep_the_clip_in_its_place() {
    let mut tl = Timeline::with_tracks(1);
    let a = tl.insert_clip(0, still(0.0, 1.0)).unwrap();
    let b = tl.insert_clip(0, still(1.0, 1.0)).unwrap();
    // Source 0..10 s, the clip shows 3..5 s.
    let mut clip = media_clip(2.0, 2.0, 3.0, 10.0);
    clip.transform.opacity.set_at(s(1.0), 0.5, true);
    let c = tl.insert_clip(0, clip).unwrap();
    let d = tl.insert_clip(0, still(4.0, 1.0)).unwrap();
    tl.set_magnetic(0, true).unwrap();
    let order =
        |tl: &Timeline| -> Vec<ClipId> { tl.tracks[0].clips.iter().map(|c| c.id).collect() };
    // Dragged to 0.5 s, past both clips before it: it shows 1.5 s more of its media
    // and stays third; packing pushes the clip after it.
    assert_eq!(tl.trim_start(c, s(0.5)).unwrap(), s(2.0));
    assert_eq!(order(&tl), [a, b, c, d]);
    assert_eq!(
        layout(&tl, 0),
        [(0.0, 1.0), (1.0, 2.0), (2.0, 5.5), (5.5, 6.5)]
    );
    let clip = tl.clip(c).unwrap();
    assert_eq!(clip.source_in, s(1.5));
    assert_eq!(
        clip.transform.opacity.keyframes[0].time,
        s(2.5),
        "on the same picture"
    );
    // No further back than the media begins.
    assert_eq!(tl.trim_start(c, s(-5.0)).unwrap(), s(2.0));
    let clip = tl.clip(c).unwrap();
    assert_eq!((clip.source_in, clip.duration), (Time::ZERO, s(5.0)));
    // Inwards the clip loses its head where it is.
    assert_eq!(tl.trim_start(c, s(4.0)).unwrap(), s(2.0));
    assert_eq!(
        layout(&tl, 0),
        [(0.0, 1.0), (1.0, 2.0), (2.0, 5.0), (5.0, 6.0)]
    );
    assert_eq!(tl.clip(c).unwrap().source_in, s(2.0));
    assert_eq!(order(&tl), [a, b, c, d]);
    check(&tl);
}

#[test]
fn trims_of_hand_edited_source_clocks_never_panic() {
    // Clips the editor never creates, as a hand-edited file may hold them: media read
    // from 10 s before its start, and a color whose source is shorter than any clip.
    let load = |clip: &str| {
        let json = format!(
            r#"{{ "version": 2,
                 "settings": {{ "canvas": [1280, 720], "frame_rate": {{ "num": 30, "den": 1 }},
                                "sample_rate": 48000, "background": [0, 0, 0, 255] }},
                 "media": [], "timeline": {{ "tracks": [ {{ "id": 1, "clips": [ {clip} ] }} ] }} }}"#
        );
        crate::Project::from_json(&json, None).unwrap().timeline
    };
    let media = r#"{ "id": 2, "start": 7056000000, "duration": 1411200000,
        "source": { "Media": { "media": 1, "video_stream": 0, "audio_stream": 1 } },
        "source_in": -7056000000, "source_len": 14112000000 }"#;
    let mut tl = load(media);
    check(&tl);
    let id = tl.tracks[0].clips[0].id;
    // Loading admits the clock as it is; no media lies before the start, so the start
    // edge stays where it is instead of being pushed past the end.
    assert_eq!(tl.clip(id).unwrap().source_in, s(-10.0));
    assert_eq!(tl.trim_start(id, s(9.0)), Ok(s(10.0)));
    assert_eq!(tl.clip(id).unwrap().duration, s(2.0));
    assert_eq!(tl.trim_start(id, s(11.0)), Ok(s(11.0)));
    // The end stops where the media ends: 9 s before its start plus 20 s.
    assert_eq!(tl.trim_end(id, s(50.0)), Ok(s(40.0)));
    check(&tl);

    let color = r#"{ "id": 2, "start": 7056000000, "duration": 1411200000,
        "source": { "Color": [1, 2, 3, 255] }, "source_in": 0, "source_len": 0 }"#;
    let mut tl = load(color);
    check(&tl);
    let id = tl.tracks[0].clips[0].id;
    assert_eq!(tl.clip(id).unwrap().duration, MIN_CLIP_DURATION);
    assert_eq!(tl.trim_end(id, s(20.0)), Ok(s(10.0) + MIN_CLIP_DURATION));
    assert_eq!(tl.trim_start(id, s(5.0)), Ok(s(10.0)));
    check(&tl);
}

#[test]
fn trim_end_limited_by_source_length() {
    let mut tl = Timeline::with_tracks(1);
    let c = tl.insert_clip(0, media_clip(0.0, 2.0, 7.0, 10.0)).unwrap();
    assert_eq!(tl.trim_end(c, s(100.0)).unwrap(), s(3.0));
    // Stills can be extended freely.
    let st = tl.insert_clip(0, still(5.0, 1.0)).unwrap();
    assert_eq!(tl.trim_end(st, s(60.0)).unwrap(), s(60.0));
}

#[test]
fn split_creates_continuous_parts() {
    let mut tl = Timeline::with_tracks(2);
    let c = tl.insert_clip(0, media_clip(1.0, 4.0, 2.0, 10.0)).unwrap();
    let other = tl.insert_clip(1, still(0.0, 1.0)).unwrap();
    let new = tl.split(&[c, other], s(3.0)).unwrap();
    assert_eq!(
        new.len(),
        1,
        "the clip not under the split point is ignored"
    );
    let left = tl.clip(c).unwrap();
    let right = tl.clip(new[0]).unwrap();
    assert_eq!((left.start, left.end()), (s(1.0), s(3.0)));
    assert_eq!((right.start, right.end()), (s(3.0), s(5.0)));
    assert_eq!(right.source_in, s(4.0));
    assert_eq!(
        left.source_time(s(2.999)) + Time::from_millis(1),
        right.source_time(s(3.0))
    );
    // Splitting exactly at a boundary does nothing.
    assert_eq!(tl.split(&[c], s(3.0)), Err(EditError::Nothing));
    check(&tl);
}

#[test]
fn audio_fades_stay_on_the_outer_edges() {
    let mut tl = Timeline::with_tracks(1);
    let mut clip = media_clip(0.0, 4.0, 0.0, 10.0);
    clip.audio.fade_in = s(1.0);
    clip.audio.fade_out = s(0.5);
    let c = tl.insert_clip(0, clip).unwrap();
    let copied = tl.copy_range(s(1.0), s(2.0));
    assert_eq!(copied.clips[0].1.audio.fade_in, Time::ZERO);
    assert_eq!(copied.clips[0].1.audio.fade_out, Time::ZERO);
    let right = tl.split(&[c], s(2.0)).unwrap()[0];
    let (left, right) = (tl.clip(c).unwrap(), tl.clip(right).unwrap());
    assert_eq!(
        (left.audio.fade_in, left.audio.fade_out),
        (s(1.0), Time::ZERO)
    );
    assert_eq!(
        (right.audio.fade_in, right.audio.fade_out),
        (Time::ZERO, s(0.5))
    );
}

#[test]
fn delete_range_with_and_without_ripple() {
    let build = || {
        let mut tl = Timeline::with_tracks(2);
        tl.insert_clip(0, media_clip(0.0, 10.0, 0.0, 10.0)).unwrap();
        tl.insert_clip(1, still(6.0, 2.0)).unwrap();
        tl.add_marker(s(9.0), "end");
        tl
    };
    // Lift: a gap remains.
    let mut tl = build();
    tl.delete_range(s(4.0), s(7.0), None, false).unwrap();
    assert_eq!(layout(&tl, 0), vec![(0.0, 4.0), (7.0, 10.0)]);
    assert_eq!(layout(&tl, 1), vec![(7.0, 8.0)]);
    assert_eq!(tl.tracks[0].clips[1].source_in, s(7.0));
    check(&tl);

    // Stitch: everything after the range moves left, markers too.
    let mut tl = build();
    tl.delete_range(s(4.0), s(7.0), None, true).unwrap();
    assert_eq!(layout(&tl, 0), vec![(0.0, 4.0), (4.0, 7.0)]);
    assert_eq!(layout(&tl, 1), vec![(4.0, 5.0)]);
    assert_eq!(tl.markers[0].time, s(6.0));
    check(&tl);

    // Locked tracks are untouched.
    let mut tl = build();
    tl.tracks[1].locked = true;
    tl.delete_range(s(4.0), s(7.0), None, true).unwrap();
    assert_eq!(layout(&tl, 1), vec![(6.0, 8.0)]);
}

#[test]
fn range_delete_only_checks_locked_partners_that_can_be_affected() {
    for magnetic in [false, true] {
        let mut tl = Timeline::with_tracks(2);
        tl.set_magnetic(0, magnetic).unwrap();
        tl.insert_clip(0, still(0.0, 2.0)).unwrap();
        let a = tl.insert_clip(0, still(2.0, 1.0)).unwrap();
        let b = tl.insert_clip(1, still(2.0, 1.0)).unwrap();
        tl.link_clips(&[a, b]).unwrap();
        tl.tracks[1].locked = true;
        let before = tl.clone();
        assert_eq!(
            tl.delete_range(s(0.5), s(1.5), None, true),
            Err(EditError::Locked)
        );
        assert_eq!(
            tl.delete_range(s(2.0), s(2.5), None, false),
            Err(EditError::Locked)
        );
        assert_eq!(tl, before);
        let cut = tl.delete_range(s(0.5), s(1.5), None, false);
        if magnetic {
            assert_eq!(cut, Err(EditError::Locked));
            assert_eq!(tl, before);
        } else {
            cut.unwrap();
            assert_eq!(layout(&tl, 0), [(0.0, 0.5), (1.5, 2.0), (2.0, 3.0)]);
            for id in [a, b] {
                assert_eq!(tl.clip(id), before.clip(id));
            }
            check(&tl);
        }
    }
}

#[test]
fn ripple_in_a_gap_commits_and_orders_chapter_markers() {
    let mut tl = Timeline::with_tracks(2);
    tl.insert_clip(0, still(0.0, 1.0)).unwrap();
    let locked = tl.insert_clip(1, still(0.0, 10.0)).unwrap();
    tl.tracks[1].locked = true;
    let inside = tl.add_marker(s(5.0), "Inside");
    let boundary = tl.add_marker(s(6.0), "At end");
    let after = tl.add_marker(s(9.0), "After");
    tl.delete_range(s(2.0), s(6.0), None, true).unwrap();
    assert_eq!(
        tl.markers
            .iter()
            .map(|marker| marker.id)
            .collect::<Vec<_>>(),
        [inside, boundary, after]
    );
    assert_eq!(tl.clip(locked).unwrap().end(), s(10.0));
    assert_eq!(
        tl.resolved_markers()
            .iter()
            .map(|m| (m.address.id, m.time))
            .collect::<Vec<_>>(),
        [(boundary, s(2.0)), (inside, s(5.0)), (after, s(5.0))]
    );
    let before = tl.clone();
    assert_eq!(
        tl.delete_range(s(7.0), s(8.0), None, true),
        Err(EditError::Nothing)
    );
    assert_eq!(tl, before);
}

#[test]
fn track_range_edits_visit_each_selected_row_once_and_keep_global_lanes() {
    let mut base = Timeline::with_tracks(2);
    let id = base.insert_clip(0, still(8.0, 2.0)).unwrap();
    let other = base.insert_clip(1, still(8.0, 2.0)).unwrap();
    base.add_marker(s(9.0), "Chapter");
    base.captions.add(s(2.0), s(9.0), "Commentary".into());
    for speed in [false, true] {
        let mut tl = base.clone();
        let apply = |tl: &mut Timeline, rows: &[usize]| {
            if speed {
                tl.speed_range(s(2.0), s(6.0), Speed::from_factor(2.0), None, Some(rows))
                    .map(|_| ())
            } else {
                tl.delete_range(s(2.0), s(6.0), Some(rows), true)
            }
        };
        assert_eq!(apply(&mut tl, &[]), Err(EditError::Nothing));
        assert_eq!(tl, base);
        apply(&mut tl, &[0, 0]).unwrap();
        assert_eq!(tl.clip(id).unwrap().start, s(if speed { 6.0 } else { 4.0 }));
        assert_eq!(tl.clip(other), base.clip(other));
        assert_eq!(tl.markers, base.markers);
        assert_eq!(tl.captions, base.captions);
        tl.validate().unwrap();
    }
}

#[test]
fn range_speed_refuses_unrepresentable_range_ends_and_later_content_atomically() {
    let mut tl = Timeline::with_tracks(1);
    let duration = s(2.0);
    let mut late = still(0.0, 2.0);
    late.start = Time::MAX - duration;
    tl.insert_clip(0, late).unwrap();
    let before = tl.clone();
    for (start, end, grid) in [
        (s(1.0), s(2.0), None),
        (Time::MAX - duration, Time::MAX, None),
        (Time::MAX - duration, Time::MAX, Some(FrameRate::FPS_30)),
        (Time::ZERO, Time::MAX, None),
    ] {
        assert!(
            tl.speed_range(start, end, Speed::from_factor(0.5), grid, None)
                .is_err()
        );
        assert_eq!(tl, before);
    }
}

#[test]
fn an_uncopied_matte_requires_its_original_timeline_and_survives_track_cleanup() {
    use crate::matte::{Matte, MatteSource};
    let mut source = Timeline::with_tracks(2);
    let mask = source.tracks[1].id;
    let mut clip = still(0.0, 1.0);
    clip.effects.matte = Some(Matte {
        source: MatteSource::Track(mask),
        mode: Default::default(),
    });
    let fg = source.insert_clip(0, clip).unwrap();
    source.trim_empty_tracks(1);
    assert_eq!(source.tracks.len(), 2);
    let mut copy = source.copy_clips(&[fg]);
    let mut foreign = Timeline::with_tracks(2);
    assert_eq!(mask, foreign.tracks[1].id);
    let before = foreign.clone();
    assert_eq!(
        foreign.paste(&copy, s(2.0), 0),
        Err(EditError::ClipboardMatte)
    );
    assert_eq!(foreign, before);
    copy.preserve_external_matte_sources = true;
    let pasted = source.paste(&copy, s(2.0), 0).unwrap();
    assert_eq!(
        source.clip(pasted[0]).unwrap().effects.matte,
        source.clip(fg).unwrap().effects.matte
    );
}

#[test]
fn loading_and_remapping_never_turn_a_missing_matte_into_a_live_track() {
    use crate::matte::{Matte, MatteSource};
    let mut tl = Timeline::with_tracks(1);
    let id = tl.insert_clip(0, still(0.0, 1.0)).unwrap();
    let missing = TrackId(tl.next_id + 1);
    tl.clip_mut(id).unwrap().effects.matte = Some(Matte {
        source: MatteSource::Track(missing),
        mode: Default::default(),
    });
    let saved = serde_json::to_string(&tl).unwrap();
    for scalar in [false, true] {
        let mut copy: Timeline = serde_json::from_str(&saved).unwrap();
        assert_ne!(copy.add_track(1), missing);
        let mut copy: Timeline = serde_json::from_str(&saved).unwrap();
        if scalar {
            copy.remap_ids_from(&mut 0).unwrap();
        } else {
            copy.remap_ids();
        }
        assert!(copy.tracks.iter().all(|track| track.id != missing));
        assert_eq!(
            copy.tracks[0].clips[0].effects.matte.unwrap().source,
            MatteSource::Track(missing)
        );
    }
}

#[test]
fn pasted_track_matte_uses_the_relocated_mask_after_reopen() {
    use crate::matte::{Matte, MatteMode, MatteSource};
    let mut tl = Timeline::with_tracks(3);
    let mask = tl.insert_clip(0, still(0.0, 1.0)).unwrap();
    let mut foreground = still(0.0, 1.0);
    foreground.effects.matte = Some(Matte {
        source: MatteSource::Track(tl.tracks[0].id),
        mode: MatteMode::LumaInverted,
    });
    let owner = tl.insert_clip(1, foreground).unwrap();
    tl.insert_clip(1, still(3.0, 1.0)).unwrap();
    for content in [tl.copy_clips(&[owner, mask]), tl.copy_range(s(0.0), s(1.0))] {
        let mut dst = tl.clone();
        let ids = dst.paste(&content, s(3.0), 1).unwrap();
        let mut project = crate::Project::default();
        project.timeline = dst;
        let saved = project.to_json(None).unwrap();
        let reopened = crate::Project::from_json(&saved, None).unwrap().timeline;
        let target = reopened.find(ids[0]).unwrap().track;
        assert_eq!(target, 2);
        assert_eq!(
            reopened.clip(ids[1]).unwrap().effects.matte,
            Some(Matte {
                source: MatteSource::Track(reopened.tracks[target].id),
                mode: MatteMode::LumaInverted,
            })
        );
        assert_eq!(
            reopened.clip(owner).unwrap().effects.matte,
            tl.clip(owner).unwrap().effects.matte
        );
    }
}

#[test]
fn a_split_mask_destination_refuses_the_paste_atomically() {
    use crate::matte::{Matte, MatteMode, MatteSource};
    let mut tl = Timeline::with_tracks(4);
    let first = tl.insert_clip(0, still(0.0, 1.0)).unwrap();
    let second = tl.insert_clip(0, still(1.0, 1.0)).unwrap();
    let mut foreground = still(0.0, 2.0);
    foreground.effects.matte = Some(Matte {
        source: MatteSource::Track(tl.tracks[0].id),
        mode: MatteMode::Alpha,
    });
    let owner = tl.insert_clip(1, foreground).unwrap();
    tl.insert_clip(2, still(4.0, 1.0)).unwrap();
    let content = tl.copy_clips(&[first, second, owner]);
    let before = tl.clone();
    assert_eq!(tl.paste(&content, s(3.0), 2), Err(EditError::Overlap));
    assert_eq!(tl, before);
}

#[test]
fn paste_at_the_time_limit_rejects_unrepresentable_offsets_and_ends_atomically() {
    let mut tl = Timeline::with_tracks(1);
    let a = tl.insert_clip(0, still(0.0, 1.0)).unwrap();
    let b = tl.insert_clip(0, still(2.0, 1.0)).unwrap();
    let content = tl.copy_clips(&[a, b]);
    let before = tl.clone();
    for at in [Time(i64::MAX), Time(i64::MAX - s(1.0).ticks())] {
        assert_eq!(tl.paste(&content, at, 0), Err(EditError::InvalidTime));
        assert_eq!(tl, before);
    }
    let at = Time(i64::MAX - s(3.0).ticks());
    tl.paste(&content, at, 0).unwrap();
    assert_eq!(tl.checked_end(), Some(Time(i64::MAX)));
    check(&tl);
}

#[test]
fn magnetic_paste_refuses_to_push_existing_content_past_the_time_limit() {
    let mut tl = Timeline::with_tracks(2);
    let id = tl.insert_clip(0, still(0.0, 1.0)).unwrap();
    let mut long = still(0.0, 1.0);
    long.duration = Time(i64::MAX);
    tl.insert_clip(1, long).unwrap();
    tl.set_magnetic(1, true).unwrap();
    let before = tl.clone();
    let content = tl.copy_clips(&[id]);
    assert_eq!(
        tl.paste(&content, Time::ZERO, 1),
        Err(EditError::InvalidTime)
    );
    assert_eq!(tl, before);
}

#[test]
fn copy_range_and_paste() {
    let mut tl = Timeline::with_tracks(2);
    tl.insert_clip(0, media_clip(0.0, 10.0, 0.0, 10.0)).unwrap();
    tl.insert_clip(1, still(2.0, 2.0)).unwrap();
    let content = tl.copy_range(s(1.0), s(3.0));
    assert_eq!(content.duration, s(2.0));
    assert_eq!(content.clips.len(), 2);
    let (track0, part0) = &content.clips[0];
    assert_eq!(
        (*track0, part0.start, part0.duration, part0.source_in),
        (0, Time::ZERO, s(2.0), s(1.0))
    );
    let (track1, part1) = &content.clips[1];
    assert_eq!((*track1, part1.start, part1.duration), (1, s(1.0), s(1.0)));

    let pasted = tl.paste(&content, s(20.0), 0).unwrap();
    assert_eq!(pasted.len(), 2);
    assert_eq!(layout(&tl, 0), vec![(0.0, 10.0), (20.0, 22.0)]);
    assert_eq!(layout(&tl, 1), vec![(2.0, 4.0), (21.0, 22.0)]);
    check(&tl);
}

#[test]
fn range_clipboard_starts_on_first_participating_row_and_preserves_gaps() {
    let mut tl = Timeline::with_tracks(4);
    for (track, time) in [(0, 0.0), (1, 4.0), (3, 4.0)] {
        tl.insert_clip(track, still(time, 1.0)).unwrap();
    }
    let content = tl.copy_range(s(4.0), s(5.0));
    let ids = tl.paste(&content, s(2.0), 0).unwrap();
    assert_eq!(tl.find(ids[0]).unwrap().track, 0);
    assert_eq!(tl.find(ids[1]).unwrap().track, 2);
}

#[test]
fn range_cut_pastes_subtitles_and_leaves_locked_sound_in_place() {
    let mut tl = Timeline::with_tracks(2);
    tl.insert_clip(0, media_clip(1.0, 3.0, 0.0, 3.0)).unwrap();
    tl.tracks[0].locked = true;
    tl.insert_clip(1, still(1.0, 1.0)).unwrap();
    let id = tl.captions.add(s(0.5), s(2.5), "subtitles".into());
    let cue = tl.captions.cue_mut(id).unwrap();
    cue.identifier = Some("cue".into());
    let fade = crate::captions::CaptionFade::preset(s(2.0));
    cue.fade = Some(fade.clone());
    let content = tl.cut_range(s(1.0), s(2.0)).unwrap();
    assert_eq!(content.clips.len(), 1);
    assert_eq!(content.captions.len(), 1);
    let pasted = tl.paste(&content, s(4.0), 1).unwrap();
    assert_eq!(pasted.len(), 1);
    assert_eq!(layout(&tl, 0), vec![(1.0, 4.0)]);
    let cue = tl.captions.cues.last().unwrap();
    assert_ne!(cue.id, id);
    assert_eq!(
        cue.fade.as_ref().unwrap().opacity_at(Time::ZERO),
        fade.opacity_at(s(0.5))
    );
    assert_eq!(
        (cue.start, cue.end, cue.identifier.as_deref()),
        (s(4.0), s(5.0), Some("cue"))
    );
    let only = tl.cut_range(s(0.5), s(1.0)).unwrap();
    assert!(only.clips.is_empty());
    assert!(tl.paste(&only, s(6.0), 0).unwrap().is_empty());
    assert_eq!(tl.captions.cues.last().unwrap().text, "subtitles");
    check(&tl);
}

#[test]
fn paste_onto_occupied_spot_uses_a_new_track() {
    let mut tl = Timeline::with_tracks(1);
    let a = tl.insert_clip(0, still(0.0, 2.0)).unwrap();
    let content = tl.copy_clips(&[a]);
    tl.paste(&content, s(1.0), 0).unwrap();
    assert_eq!(tl.tracks.len(), 2);
    assert_eq!(layout(&tl, 1), vec![(1.0, 3.0)]);
    check(&tl);
}

#[test]
fn detach_audio_splits_streams() {
    let mut tl = Timeline::with_tracks(1);
    let c = tl.insert_clip(0, media_clip(1.0, 3.0, 0.0, 10.0)).unwrap();
    let audio = tl.detach_audio(c).unwrap();
    assert_eq!(tl.tracks.len(), 2, "a track is created below");
    let video_clip = tl.clip(c).unwrap();
    let audio_clip = tl.clip(audio).unwrap();
    assert!(video_clip.source.has_video() && !video_clip.source.has_audio());
    assert!(audio_clip.source.has_audio() && !audio_clip.source.has_video());
    assert_eq!(
        (audio_clip.start, audio_clip.duration),
        (video_clip.start, video_clip.duration)
    );
    assert_eq!(tl.find(audio).unwrap().track, 0);
    assert_eq!(tl.find(c).unwrap().track, 1);
    assert_eq!(tl.detach_audio(c), Err(EditError::Nothing));
    check(&tl);
}

#[test]
fn markers_and_ids() {
    let mut tl = Timeline::with_tracks(1);
    let m2 = tl.add_marker(s(2.0), "b");
    let m1 = tl.add_marker(s(1.0), "a");
    assert_eq!(
        tl.markers.iter().map(|m| m.id).collect::<Vec<_>>(),
        vec![m1, m2]
    );
    tl.move_marker(m1, s(3.0)).unwrap();
    assert_eq!(tl.markers[1].id, m1);
    tl.remove_marker(m2).unwrap();
    assert_eq!(tl.remove_marker(m2), Err(EditError::NotFound));
}

#[test]
fn ids_survive_serialization_without_reuse() {
    let mut tl = Timeline::with_tracks(1);
    let a = tl.insert_clip(0, still(0.0, 1.0)).unwrap();
    let json = serde_json::to_string(&tl).unwrap();
    let mut loaded: Timeline = serde_json::from_str(&json).unwrap();
    assert_eq!(loaded, tl);
    // Simulate an older file without the id counter.
    let stripped = json.replace(&format!(",\"next_id\":{}", tl.next_id), "");
    let mut old: Timeline = serde_json::from_str(&stripped).unwrap();
    let b = old.insert_clip(0, still(2.0, 1.0)).unwrap();
    assert!(b.0 > a.0 && b != a);
    let c = loaded.insert_clip(0, still(5.0, 1.0)).unwrap();
    assert!(c.0 > a.0);
}

#[test]
fn link_ids_survive_serialization_without_reuse() {
    let mut tl = Timeline::with_tracks(1);
    let a = tl.insert_clip(0, still(0.0, 1.0)).unwrap();
    // The link is the newest id.
    let link = tl.new_link_id();
    let r = tl.find(a).unwrap();
    tl.tracks[r.track].clips[r.index].link = Some(link);
    let json = serde_json::to_string(&tl).unwrap();
    assert!(json.contains(&format!("\"link\":{}", link.0)));
    let loaded: Timeline = serde_json::from_str(&json).unwrap();
    assert_eq!(loaded, tl);
    // An older file without the id counter.
    let stripped = json.replace(&format!(",\"next_id\":{}", tl.next_id), "");
    let mut old: Timeline = serde_json::from_str(&stripped).unwrap();
    assert_ne!(old.new_link_id(), link);
    // Clips without a link store none.
    let mut plain = Timeline::with_tracks(1);
    plain.insert_clip(0, still(0.0, 1.0)).unwrap();
    assert!(!serde_json::to_string(&plain).unwrap().contains("link"));
}

#[test]
fn sync_group_ids_survive_serialization_without_reuse() {
    let mut tl = Timeline::with_tracks(2);
    let a = tl.insert_clip(0, still(0.0, 1.0)).unwrap();
    let b = tl.insert_clip(1, still(0.0, 1.0)).unwrap();
    // The group is the newest id.
    let group = tl.new_sync_group_id();
    for id in [a, b] {
        let r = tl.find(id).unwrap();
        tl.tracks[r.track].clips[r.index].sync_group = Some(group);
    }
    let json = serde_json::to_string(&tl).unwrap();
    assert!(json.contains(&format!("\"sync_group\":{}", group.0)));
    let loaded: Timeline = serde_json::from_str(&json).unwrap();
    assert_eq!(loaded, tl);
    // An older file without the id counter.
    let stripped = json.replace(&format!(",\"next_id\":{}", tl.next_id), "");
    let mut old: Timeline = serde_json::from_str(&stripped).unwrap();
    assert_eq!(old.next_id, 0);
    let fresh = old.new_sync_group_id();
    assert!(fresh.0 > group.0, "{fresh:?}");
    // Clips without a group store none.
    let mut plain = Timeline::with_tracks(1);
    plain.insert_clip(0, still(0.0, 1.0)).unwrap();
    assert!(
        !serde_json::to_string(&plain)
            .unwrap()
            .contains("sync_group")
    );
}

#[test]
fn clips_at_skips_locked_tracks() {
    let mut tl = Timeline::with_tracks(2);
    let a = tl.insert_clip(0, still(0.0, 2.0)).unwrap();
    tl.insert_clip(1, still(0.0, 2.0)).unwrap();
    tl.tracks[1].locked = true;
    assert_eq!(tl.clips_at(s(1.0)), vec![a]);
}

#[test]
fn keyframes_follow_trims_and_splits() {
    let mut tl = Timeline::with_tracks(1);
    let mut clip = media_clip(0.0, 6.0, 0.0, 10.0);
    // Opacity fades from 0 at 1 s to 1 at 5 s (clip-relative).
    clip.transform.opacity.set_at(s(1.0), 0.0, true);
    clip.transform.opacity.set_at(s(5.0), 1.0, true);
    let id = tl.insert_clip(0, clip).unwrap();
    let value_at = |tl: &Timeline, id: ClipId, t: f64| {
        let c = tl.clip(id).unwrap();
        c.transform.opacity.at(s(t) - c.start)
    };
    let mid = value_at(&tl, id, 3.0);
    // Trimming the start must not change what is shown at a given timeline time.
    tl.trim_start(id, s(2.0)).unwrap();
    assert!((value_at(&tl, id, 3.0) - mid).abs() < 1e-6);
    // Same for splitting.
    let right = tl.split(&[id], s(4.0)).unwrap()[0];
    assert!((value_at(&tl, id, 3.0) - mid).abs() < 1e-6);
    let before_split = {
        let mut probe = Animatable::constant(0.0f32);
        probe.set_at(s(1.0), 0.0, true);
        probe.set_at(s(5.0), 1.0, true);
        probe.at(s(4.5))
    };
    assert!((value_at(&tl, right, 4.5) - before_split).abs() < 1e-6);
}

#[test]
fn transitions_pair_with_touching_neighbours() {
    use crate::transition::{DEFAULT_TRANSITION, Transition, TransitionKind};
    let mut tl = Timeline::with_tracks(1);
    let a = tl.insert_clip(0, still(0.0, 3.0)).unwrap();
    let b = tl.insert_clip(0, still(3.0, 3.0)).unwrap();
    let c = tl.insert_clip(0, still(8.0, 3.0)).unwrap();
    let fade = Transition {
        easing: None,
        kind: TransitionKind::Fade,
        duration: DEFAULT_TRANSITION,
    };
    tl.set_transition(a, Edge::End, Some(fade)).unwrap();
    assert_eq!(tl.clip(b).unwrap().transitions.start, Some(fade), "paired");
    assert_eq!(tl.tracks[0].transition_between(0), Some(fade));
    // The gap before c: a single-edge transition only.
    tl.set_transition(c, Edge::Start, Some(fade)).unwrap();
    assert_eq!(tl.clip(b).unwrap().transitions.end, None);
    assert_eq!(tl.tracks[0].transition_between(1), None);
    // Too long for the clips: limited.
    let long = Transition {
        easing: None,
        duration: s(10.0),
        ..fade
    };
    tl.set_transition(c, Edge::End, Some(long)).unwrap();
    assert_eq!(
        tl.clip(c).unwrap().transitions.end.unwrap().duration,
        s(2.0),
        "3 s clip minus the 1 s start transition"
    );
    // Removing from either side removes the pair.
    tl.set_transition(b, Edge::Start, None).unwrap();
    assert_eq!(tl.clip(a).unwrap().transitions.end, None);
    // Splitting does not put transitions on the cut.
    tl.set_transition(c, Edge::Start, Some(fade)).unwrap();
    let right = tl.split(&[c], s(9.5)).unwrap()[0];
    assert!(tl.clip(c).unwrap().transitions.end.is_none());
    assert!(tl.clip(right).unwrap().transitions.start.is_none());
    assert!(tl.clip(right).unwrap().transitions.end.is_some());
}

fn audio_only(start: f64, duration: f64) -> Clip {
    Clip {
        source: ClipSource::Media {
            media: MediaId(2),
            video_stream: None,
            audio_stream: Some(0),
        },
        ..media_clip(start, duration, 0.0, 60.0)
    }
}

fn transition(kind: crate::transition::TransitionKind, seconds: f64) -> Transition {
    Transition {
        easing: None,
        kind,
        duration: s(seconds),
    }
}

/// Lengths of a clip's start and end transitions in seconds (0 = none).
fn edge_lengths(tl: &Timeline, id: ClipId) -> (f64, f64) {
    let edges = tl.clip(id).unwrap().transitions;
    let length = |t: Option<Transition>| t.map_or(0.0, |t| t.duration.as_seconds());
    (length(edges.start), length(edges.end))
}

#[test]
fn transitions_between_clips_shrink_with_the_clips() {
    use crate::transition::TransitionKind;
    let mut tl = Timeline::with_tracks(1);
    let a = tl.insert_clip(0, media_clip(0.0, 5.0, 0.0, 20.0)).unwrap();
    let b = tl.insert_clip(0, media_clip(5.0, 5.0, 5.0, 20.0)).unwrap();
    tl.set_transition(a, Edge::End, Some(transition(TransitionKind::Fade, 2.0)))
        .unwrap();
    // The incoming clip is trimmed to half a second.
    tl.trim_end(b, s(5.5)).unwrap();
    let between = tl.tracks[0].transition_between(0).unwrap();
    assert_eq!(between.duration, s(0.5), "limited to the incoming clip");
    assert_eq!(edge_lengths(&tl, a), (0.0, 0.5));
    assert_eq!(
        edge_lengths(&tl, b),
        (0.5, 0.0),
        "both edges stay identical"
    );
    // The outgoing clip is never drawn after the incoming one has ended.
    assert!(tl.clip(a).unwrap().end() + between.duration / 2 <= tl.clip(b).unwrap().end());
    // Same for the outgoing clip.
    tl.trim_start(a, s(4.8)).unwrap();
    assert_eq!(edge_lengths(&tl, a), (0.0, 0.2));
    assert_eq!(edge_lengths(&tl, b), (0.2, 0.0));
    check(&tl);
}

#[test]
fn clips_brought_together_share_one_fitting_transition() {
    use crate::transition::{Direction, TransitionKind};
    let fade_out = transition(TransitionKind::Fade, 3.75);
    let build = || {
        let mut tl = Timeline::with_tracks(1);
        let a = tl.insert_clip(0, still(0.0, 5.0)).unwrap();
        let b = tl.insert_clip(0, still(7.0, 1.0)).unwrap();
        tl.set_transition(a, Edge::End, Some(fade_out)).unwrap();
        let wipe = transition(TransitionKind::Wipe(Direction::Right), 0.5);
        tl.set_transition(b, Edge::Start, Some(wipe)).unwrap();
        tl.set_transition(b, Edge::End, Some(transition(TransitionKind::Fade, 0.25)))
            .unwrap();
        (tl, a, b)
    };
    // The outgoing clip's settings apply. With them, b's transitions last 4 s, so in
    // the 1 s clip each keeps a quarter of its length.
    let expected = Some(transition(TransitionKind::Fade, 0.9375));
    let assert_paired = |tl: &Timeline, a: ClipId, b: ClipId| {
        assert_eq!(tl.tracks[0].transition_between(0), expected);
        assert_eq!(tl.clip(a).unwrap().transitions.end, expected);
        assert_eq!(tl.clip(b).unwrap().transitions.start, expected);
        assert_eq!(edge_lengths(tl, b), (0.9375, 0.0625));
        check(tl);
    };

    let (mut tl, a, b) = build();
    tl.move_clips(&[b], s(-2.0), 0).unwrap();
    assert_paired(&tl, a, b);

    let (mut tl, a, b) = build();
    let content = tl.copy_clips(&[b]);
    tl.delete_clips(&[b]).unwrap();
    let pasted = tl.paste(&content, s(5.0), 0).unwrap();
    assert_paired(&tl, a, pasted[0]);
}

#[test]
fn single_edge_transitions_fit_into_trimmed_and_split_clips() {
    use crate::transition::TransitionKind;
    let mut tl = Timeline::with_tracks(1);
    let c = tl.insert_clip(0, still(0.0, 10.0)).unwrap();
    tl.set_transition(c, Edge::Start, Some(transition(TransitionKind::Fade, 3.0)))
        .unwrap();
    tl.set_transition(c, Edge::End, Some(transition(TransitionKind::Fade, 2.0)))
        .unwrap();
    tl.trim_end(c, s(4.0)).unwrap();
    assert_eq!(edge_lengths(&tl, c), (2.4, 1.6));
    let right = tl.split(&[c], s(1.0)).unwrap()[0];
    assert_eq!(edge_lengths(&tl, c), (1.0, 0.0));
    assert_eq!(edge_lengths(&tl, right), (0.0, 1.6));
    check(&tl);
}

#[test]
fn transitions_of_a_trimmed_clip_shrink_in_proportion() {
    use crate::transition::TransitionKind;
    let build = || {
        let mut tl = Timeline::with_tracks(1);
        let c = tl.insert_clip(0, still(0.0, 10.0)).unwrap();
        tl.set_transition(c, Edge::Start, Some(transition(TransitionKind::Fade, 3.0)))
            .unwrap();
        tl.set_transition(c, Edge::End, Some(transition(TransitionKind::Fade, 2.0)))
            .unwrap();
        (tl, c)
    };
    // While they fit, the transitions keep their lengths.
    let (mut tl, c) = build();
    tl.trim_end(c, s(5.0)).unwrap();
    assert_eq!(edge_lengths(&tl, c), (3.0, 2.0));
    // 5 s of transitions in a 4 s clip: both keep 80 %, whichever edge was trimmed.
    tl.trim_end(c, s(4.0)).unwrap();
    assert_eq!(edge_lengths(&tl, c), (2.4, 1.6));
    let (mut tl, c) = build();
    tl.trim_start(c, s(6.0)).unwrap();
    assert_eq!(edge_lengths(&tl, c), (2.4, 1.6));
    // Fitted transitions are left alone.
    let before = tl.clone();
    tl.tracks[0].fit_transitions();
    assert_eq!(tl, before);
    check(&tl);
}

#[test]
fn trimming_a_clip_shrinks_its_cross_fade_and_fade_out_alike() {
    use crate::transition::TransitionKind;
    let mut tl = Timeline::with_tracks(1);
    let a = tl.insert_clip(0, still(0.0, 5.0)).unwrap();
    let b = tl.insert_clip(0, still(5.0, 10.0)).unwrap();
    tl.set_transition(a, Edge::End, Some(transition(TransitionKind::Fade, 1.0)))
        .unwrap();
    tl.set_transition(b, Edge::End, Some(transition(TransitionKind::Fade, 3.0)))
        .unwrap();
    // 4 s of transitions in the 2 s left of b: each keeps half its length.
    tl.trim_end(b, s(7.0)).unwrap();
    assert_eq!(edge_lengths(&tl, a), (0.0, 0.5));
    assert_eq!(edge_lengths(&tl, b), (0.5, 1.5));
    assert_eq!(tl.tracks[0].transition_between(0).unwrap().duration, s(0.5));
    check(&tl);
}

#[test]
fn a_short_clip_between_two_shares_its_room_evenly() {
    use crate::transition::TransitionKind;
    let mut tl = Timeline::with_tracks(1);
    let a = tl.insert_clip(0, still(0.0, 5.0)).unwrap();
    let b = tl.insert_clip(0, still(5.0, 5.0)).unwrap();
    let c = tl.insert_clip(0, still(10.0, 5.0)).unwrap();
    tl.set_magnetic(0, true).unwrap();
    let fade = Some(transition(TransitionKind::Fade, 2.0));
    tl.set_transition(a, Edge::End, fade).unwrap();
    tl.set_transition(b, Edge::End, fade).unwrap();
    tl.trim_end(b, s(6.0)).unwrap();
    assert_eq!(layout(&tl, 0), vec![(0.0, 5.0), (5.0, 6.0), (6.0, 11.0)]);
    assert_eq!(edge_lengths(&tl, a), (0.0, 0.5));
    assert_eq!(edge_lengths(&tl, b), (0.5, 0.5));
    assert_eq!(edge_lengths(&tl, c), (0.5, 0.0));
    let track = &tl.tracks[0];
    assert_eq!(track.transition_between(0).unwrap().duration, s(0.5));
    assert_eq!(track.transition_between(1).unwrap().duration, s(0.5));
    check(&tl);
}

#[test]
fn transitions_without_room_are_removed() {
    use crate::transition::TransitionKind;
    let mut tl = Timeline::with_tracks(1);
    let a = tl.insert_clip(0, still(0.0, 5.0)).unwrap();
    let b = tl.insert_clip(0, still(5.0, 5.0)).unwrap();
    let fade = |seconds| Some(transition(TransitionKind::Fade, seconds));
    tl.set_transition(a, Edge::Start, fade(1.0)).unwrap();
    tl.set_transition(a, Edge::End, fade(1.0)).unwrap();
    tl.set_transition(b, Edge::End, fade(3.0)).unwrap();
    // b at its shortest: its 4 s of transitions would keep less than a millisecond.
    tl.trim_end(b, Time::ZERO).unwrap();
    assert_eq!(tl.clip(b).unwrap().duration, MIN_CLIP_DURATION);
    assert_eq!(edge_lengths(&tl, a), (1.0, 0.0), "the pair is gone");
    assert!(tl.clip(b).unwrap().transitions.is_empty());
    assert_eq!(tl.tracks[0].transition_between(0), None);
    check(&tl);

    // A new transition that does not fit leaves the edges as they are.
    let c = tl.insert_clip(0, still(20.0, 2.0)).unwrap();
    tl.set_transition(c, Edge::End, fade(2.0)).unwrap();
    tl.set_transition(c, Edge::Start, fade(1.0)).unwrap();
    assert_eq!(edge_lengths(&tl, c), (0.0, 2.0));
}

#[test]
fn overlong_transitions_are_fitted_when_loading() {
    use crate::transition::{Direction, TransitionKind};
    // As older versions could save it: more transitions than clip.
    let mut tl = Timeline::with_tracks(1);
    let a = tl.insert_clip(0, still(0.0, 4.0)).unwrap();
    let b = tl.insert_clip(0, still(4.0, 1.0)).unwrap();
    let clips = &mut tl.tracks[0].clips;
    clips[0].transitions = EdgeTransitions {
        start: Some(transition(TransitionKind::Fade, 3.0)),
        end: Some(transition(TransitionKind::Fade, 2.0)),
    };
    clips[1].transitions.start = Some(transition(TransitionKind::Wipe(Direction::Up), 2.0));
    let json = serde_json::to_string(&tl).unwrap();
    let loaded: Timeline = serde_json::from_str(&json).unwrap();
    // a's transitions keep 80 %; the pair also fits into b and takes a's settings.
    assert_eq!(edge_lengths(&loaded, a), (2.4, 1.0));
    assert_eq!(edge_lengths(&loaded, b), (1.0, 0.0));
    assert_eq!(
        loaded.clip(b).unwrap().transitions.start,
        Some(transition(TransitionKind::Fade, 1.0))
    );
    check(&loaded);
    // Fitted timelines load unchanged.
    let json = serde_json::to_string(&loaded).unwrap();
    assert_eq!(serde_json::from_str::<Timeline>(&json).unwrap(), loaded);
}

#[test]
fn stored_transitions_longer_than_the_clips_are_limited() {
    use crate::transition::TransitionKind;
    // As older versions could save it: longer than the incoming clip.
    let fade = Some(transition(TransitionKind::Fade, 2.0));
    let mut track = Track::new(TrackId(1));
    let mut a = still(0.0, 5.0);
    a.transitions.end = fade;
    let mut b = still(5.0, 0.5);
    b.transitions.start = fade;
    track.clips = vec![a, b];
    assert_eq!(track.transition_between(0).unwrap().duration, s(0.5));
}

#[test]
fn transitions_never_pair_with_audio_clips() {
    use crate::transition::TransitionKind;
    let mut tl = Timeline::with_tracks(1);
    let title = tl.insert_clip(0, still(5.0, 5.0)).unwrap();
    let mic = tl.insert_clip(0, audio_only(10.0, 10.0)).unwrap();
    let fade = Some(transition(TransitionKind::Fade, 1.0));
    tl.set_transition(title, Edge::End, fade).unwrap();
    assert_eq!(tl.clip(title).unwrap().transitions.end, fade, "a fade-out");
    assert_eq!(tl.clip(mic).unwrap().transitions.start, None);
    assert_eq!(tl.tracks[0].transition_between(0), None);
    // Transitions are visual.
    assert_eq!(
        tl.set_transition(mic, Edge::Start, fade),
        Err(EditError::Nothing)
    );
    // An edge left on an audio clip (older projects) neither pairs nor survives edits.
    tl.tracks[0].clips[1].transitions.start = fade;
    assert_eq!(tl.tracks[0].transition_between(0), None);
    tl.trim_end(mic, s(15.0)).unwrap();
    assert!(tl.clip(mic).unwrap().transitions.is_empty());
    assert_eq!(tl.clip(title).unwrap().transitions.end, fade);
}

#[test]
fn copied_ranges_have_no_transitions_at_the_cuts() {
    use crate::transition::TransitionKind;
    let mut tl = Timeline::with_tracks(1);
    let c = tl.insert_clip(0, media_clip(0.0, 10.0, 0.0, 10.0)).unwrap();
    let fade = Some(transition(TransitionKind::Fade, 1.0));
    tl.set_transition(c, Edge::Start, fade).unwrap();
    tl.set_transition(c, Edge::End, fade).unwrap();
    // Ranges from the clip's own start or to its own end keep that edge.
    let head = tl.copy_range(s(0.0), s(3.0));
    assert_eq!(
        head.clips[0].1.transitions,
        EdgeTransitions {
            start: fade,
            end: None
        }
    );
    let tail = tl.copy_range(s(8.0), s(12.0));
    assert_eq!(
        tail.clips[0].1.transitions,
        EdgeTransitions {
            start: None,
            end: fade
        }
    );
    // The middle was fully visible: no fades when pasted.
    let middle = tl.copy_range(s(4.0), s(6.0));
    assert!(middle.clips[0].1.transitions.is_empty());
    let pasted = tl.paste(&middle, s(20.0), 0).unwrap();
    assert!(tl.clip(pasted[0]).unwrap().transitions.is_empty());
    check(&tl);
}

fn color(start: Time, duration: Time) -> Clip {
    Clip::new(
        start,
        duration,
        ClipSource::Color([0, 0, 255, 255]),
        Time::ZERO,
        None,
    )
}

#[test]
fn ungrouping_a_retimed_group_keeps_its_clips_within_their_media() {
    // A group inside a group played at 2.5×: its end, mapped to the outer timeline
    // rounded up, would read a tick past the end of its content.
    let mut tl = Timeline::with_tracks(2);
    let inner = tl
        .insert_clip(0, color(Time::ZERO, Time(1_176_000_003)))
        .unwrap();
    let inner = tl.group_clips(&[inner]).unwrap();
    let other = tl
        .insert_clip(1, color(Time(588_000_000), Time(1_176_000_003)))
        .unwrap();
    let outer = tl.group_clips(&[inner, other]).unwrap();
    assert_eq!(
        tl.retime_edge(&[outer], Edge::End, Time(705_600_000)),
        Ok(Time(705_600_000))
    );
    tl.ungroup_clip(outer).unwrap();
    check(&tl);
    for clip in tl.tracks.iter().flat_map(|track| &track.clips) {
        if let Some(max) = clip.max_duration() {
            assert!(
                clip.duration <= max,
                "{:?}: {:?} > {max:?}",
                clip.id,
                clip.duration
            );
        }
    }
    // So loading what was saved gives the same timeline, and saving it again the same file.
    let mut project = crate::Project::default();
    project.timeline = tl.clone();
    let json = project.to_json(None).unwrap();
    let loaded = crate::Project::from_json(&json, None).unwrap();
    assert_eq!(loaded.timeline, tl);
    assert_eq!(loaded.to_json(None).unwrap(), json);
}

#[test]
fn ungrouping_a_retimed_recording_stops_each_file_at_its_end() {
    // Two files played whole one after the other (or a frame apart), grouped and played
    // at 2.5×: mapped and rounded up, the first would read a tick past its end. It stops
    // there when nothing follows it right away; where the second file touched it, that
    // would leave a gap before the second, so the group stays (on any track).
    for (magnetic, apart) in [(false, false), (true, false), (false, true)] {
        let mut tl = Timeline::with_tracks(1);
        tl.tracks[0].magnetic = magnetic;
        let first = Time(1_176_000_003);
        let second = if apart { first + s(1.0 / 30.0) } else { first };
        let mut ids = Vec::new();
        for (start, len) in [(Time::ZERO, first), (second, s(1.0))] {
            let mut clip = media_clip(0.0, 1.0, 0.0, 1.0);
            (clip.start, clip.duration, clip.source_len) = (start, len, Some(len));
            ids.push(tl.insert_clip(0, clip).unwrap());
        }
        let group = tl.group_clips(&ids).unwrap();
        let end = tl.clip(group).unwrap().start + Time(705_600_000);
        tl.retime_edge(&[group], Edge::End, end).unwrap();
        let before = tl.clone();
        let result = tl.ungroup_clip(group);
        if apart {
            assert_eq!(result.map(|ids| ids.len()), Ok(2));
            check(&tl);
            let clip = &tl.tracks[0].clips[0];
            assert_eq!(Some(clip.duration), clip.max_duration());
        } else {
            assert!(
                matches!(&result, Err(EditError::UnsupportedGroup(reason)) if reason.contains("gap")),
                "magnetic {magnetic}: {result:?}"
            );
            assert_eq!(tl, before);
        }
    }
}

#[test]
fn ungrouping_a_retimed_group_never_separates_clips_that_touched() {
    // Two files of 1 s and a tick, played whole one after the other with a cross-fade
    // between them (or without one), grouped and played at 2×: mapped and rounded up,
    // the first would read a tick past its media. Stopped there, it would end a tick
    // before the second, which breaks the cross-fade into two fades to and from nothing
    // (or shows nothing for the frame at that tick): the group stays.
    use crate::transition::TransitionKind;
    for fade in [true, false] {
        let mut tl = Timeline::with_tracks(1);
        let len = Time(705_600_001);
        let mut ids = Vec::new();
        for (media, start) in [(1, Time::ZERO), (2, len)] {
            let mut clip = media_clip(0.0, 1.0, 0.0, 1.0);
            clip.source = ClipSource::Media {
                media: MediaId(media),
                video_stream: Some(0),
                audio_stream: None,
            };
            (clip.start, clip.duration, clip.source_len) = (start, len, Some(len));
            ids.push(tl.insert_clip(0, clip).unwrap());
        }
        if fade {
            let fade = Transition {
                easing: None,
                kind: TransitionKind::Fade,
                duration: s(0.5),
            };
            tl.set_transition(ids[0], Edge::End, Some(fade)).unwrap();
            assert!(tl.tracks[0].transition_between(0).is_some());
        }
        let group = tl.group_clips(&ids).unwrap();
        tl.set_speed(&[group], Speed::from_factor(2.0), None)
            .unwrap();
        let before = tl.clone();
        let result = tl.ungroup_clip(group);
        assert!(
            matches!(&result, Err(EditError::UnsupportedGroup(reason)) if reason.contains("gap")),
            "fade {fade}: {result:?}"
        );
        assert_eq!(tl, before);
    }
}

#[test]
fn a_range_copy_ending_just_after_a_clip_starts_pastes() {
    // The range takes three ticks of the second color: too short to be a clip.
    let frame = Time(crate::time::TICKS_PER_SECOND / 30);
    let mut tl = Timeline::with_tracks(1);
    tl.insert_clip(0, color(frame * 30, frame * 30)).unwrap();
    tl.insert_clip(0, color(frame * 60 + Time(3), frame * 30))
        .unwrap();
    let content = tl.copy_range(frame * 40, frame * 60 + Time(5));
    assert_eq!(content.clips.len(), 1, "{:?}", content.clips);
    assert_eq!(content.duration, frame * 20 + Time(5));
    let pasted = tl.paste(&content, frame * 200, 0).unwrap();
    assert_eq!(pasted.len(), 1);
    check(&tl);
}

#[test]
fn a_paste_that_fails_changes_nothing() {
    // The second clip is too short to be one, so nothing is pasted, not even the first.
    let mut tl = Timeline::with_tracks(1);
    tl.insert_clip(0, color(Time::ZERO, s(1.0))).unwrap();
    let before = tl.clone();
    let content = ClipboardContent {
        clips: vec![(0, color(Time::ZERO, s(1.0))), (0, color(s(1.0), Time(2)))],
        duration: s(1.0) + Time(2),
        ..Default::default()
    };
    assert_eq!(tl.paste(&content, s(5.0), 0), Err(EditError::InvalidTime));
    assert_eq!(tl, before);
}
