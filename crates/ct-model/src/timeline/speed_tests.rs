//! Tests of clip speed, stills and the operations that insert time on all tracks.

use super::*;
use crate::animation::{Easing, SPLIT_TOLERANCE};
use crate::annotation::{Annotation, ShapeKind};
use crate::cursor_effects::ClickRings;
use crate::effects::FreezeRegion;
use crate::transition::TransitionKind;

const FPS30: FrameRate = FrameRate::FPS_30;

fn s(seconds: f64) -> Time {
    Time::from_seconds(seconds)
}

fn x(factor: f64) -> Speed {
    Speed::from_factor(factor)
}

fn frame() -> Time {
    FPS30.frame_duration()
}

fn media(media: u64, video: bool, audio: bool) -> ClipSource {
    ClipSource::Media {
        media: MediaId(media),
        video_stream: video.then_some(0),
        audio_stream: audio.then_some(1),
    }
}

/// A screen recording clip (video and system audio) of media `id`, `len` seconds long.
fn screen(id: u64, start: f64, duration: f64, source_in: f64, len: f64) -> Clip {
    Clip::new(
        s(start),
        s(duration),
        media(id, true, true),
        s(source_in),
        Some(s(len)),
    )
}

/// The microphone of a recording: an audio-only clip of the same media.
fn microphone(id: u64, start: f64, duration: f64, source_in: f64, len: f64) -> Clip {
    Clip {
        source: media(id, false, true),
        ..screen(id, start, duration, source_in, len)
    }
}

/// A video-only clip (a webcam file).
fn camera(id: u64, start: f64, duration: f64, source_in: f64, len: f64) -> Clip {
    Clip {
        source: media(id, true, false),
        ..screen(id, start, duration, source_in, len)
    }
}

fn callout(start: f64, duration: f64) -> Clip {
    Clip::new(
        s(start),
        s(duration),
        ClipSource::Annotation(Box::new(Annotation::shape(
            ShapeKind::Rectangle,
            [255, 0, 0, 255],
        ))),
        Time::ZERO,
        None,
    )
}

fn color(start: f64, duration: f64) -> Clip {
    Clip::new(
        s(start),
        s(duration),
        ClipSource::Color([0, 0, 255, 255]),
        Time::ZERO,
        None,
    )
}

/// A picture file: media without a length.
fn picture(start: f64, duration: f64) -> Clip {
    Clip::new(
        s(start),
        s(duration),
        media(7, true, false),
        Time::ZERO,
        None,
    )
}

fn at_speed(mut clip: Clip, speed: Speed) -> Clip {
    clip.speed = speed;
    clip
}

/// (start, end) pairs of a track in seconds.
fn layout(tl: &Timeline, track: usize) -> Vec<(f64, f64)> {
    tl.tracks[track]
        .clips
        .iter()
        .map(|c| (c.start.as_seconds(), c.end().as_seconds()))
        .collect()
}

fn clip_on(tl: &Timeline, track: usize, index: usize) -> &Clip {
    &tl.tracks[track].clips[index]
}

/// The ids of a track's clips in their order.
fn ids(tl: &Timeline, track: usize) -> Vec<ClipId> {
    tl.tracks[track].clips.iter().map(|c| c.id).collect()
}

fn check(tl: &Timeline) {
    tl.validate().unwrap();
}

fn fade(seconds: f64) -> Option<Transition> {
    Some(Transition {
        easing: None,
        kind: TransitionKind::Fade,
        duration: s(seconds),
    })
}

/// The frame of a 30 fps file that the decoder shows at media time `st`: it accepts
/// frames up to half a time base (here 1/90 000 s) late.
fn shown_frame(st: Time) -> i64 {
    let tolerance = Time::from_rational(1, 1, 180_000) + Time(1);
    FPS30.frame_at(st + tolerance)
}

// ---------------------------------------------------------------- mapping

#[test]
fn source_time_maps_through_the_speed() {
    let mut clip = screen(1, 2.0, 4.0, 1.0, 60.0);
    assert_eq!(clip.source_time(s(3.5)), s(2.5), "normal speed as before");
    clip.speed = x(2.0);
    assert_eq!(clip.source_time(s(3.0)), s(3.0));
    assert_eq!(clip.source_time(s(1.0)), s(-1.0), "before the clip");
    assert_eq!(clip.source_span(), s(8.0));
    assert_eq!(clip.source_out(), s(9.0));
    assert_eq!(clip.timeline_time(s(3.0)), Some(s(3.0)));
    clip.speed = x(0.5);
    assert_eq!(clip.source_time(s(3.0)), s(1.5));
    assert_eq!(clip.source_time(s(1.0)), s(0.5));
    assert_eq!(clip.source_out(), s(3.0));
    assert_eq!(clip.timeline_time(s(2.0)), Some(s(4.0)));
    clip.speed = Speed::STILL;
    for t in [0.0, 2.0, 3.0, 9.0] {
        assert_eq!(clip.source_time(s(t)), s(1.0), "{t}");
    }
    assert_eq!(clip.source_span(), Time::ZERO);
    assert_eq!(clip.timeline_time(s(2.0)), None);
    assert!(clip.is_still() && !clip.can_change_speed());
}

#[test]
fn timeline_time_is_the_minimal_inverse() {
    for ppm in [
        100_000, 333_333, 999_999, 1_000_000, 1_000_001, 2_500_000, 7_000_000, 10_000_000,
    ] {
        let clip = at_speed(screen(1, 1.0, 2.0, 0.5, 600.0), Speed::from_ppm(ppm));
        let span = clip.source_span().ticks();
        for k in 0..2_000 {
            let st = clip.source_in + Time(k * span / 2_000 + k % 7);
            let t = clip.timeline_time(st).unwrap();
            assert!(clip.source_time(t) >= st, "{ppm} {k}");
            assert!(clip.source_time(t - Time(1)) < st, "{ppm} {k}");
        }
    }
}

#[test]
fn edge_frames_are_the_frames_shown_at_the_edges() {
    // At 10× the last output frame starts one frame before the end and shows the
    // media ten frames before the clip's out point, not the instant before it.
    let mut clip = at_speed(screen(1, 1.0, 1.0, 2.0, 60.0), x(10.0));
    let last = FPS30.snap_floor(clip.end() - Time(1));
    assert_eq!(last, clip.end() - frame());
    assert_eq!(clip.edge_frame(Edge::End, FPS30), clip.source_time(last));
    assert_eq!(
        clip.edge_frame(Edge::End, FPS30),
        clip.source_out() - frame() * 10
    );
    assert_eq!(clip.edge_frame(Edge::Start, FPS30), clip.source_in);
    // Off the frame grid: the first frame boundary inside the clip.
    clip.start = s(1.0) + Time(5);
    assert_eq!(
        clip.edge_frame(Edge::Start, FPS30),
        clip.source_time(s(1.0) + frame())
    );
    // A clip shorter than a frame shows its own media at both edges.
    clip.duration = Time(1_000);
    for edge in [Edge::Start, Edge::End] {
        let st = clip.edge_frame(edge, FPS30);
        assert!(st >= clip.source_in && st < clip.source_out(), "{edge:?}");
    }
    // Stills show their frame.
    let still = at_speed(camera(1, 0.0, 3.0, 4.0, 10.0), Speed::STILL);
    assert_eq!(still.edge_frame(Edge::End, FPS30), s(4.0));
}

#[test]
fn baked_transforms_hold_the_values_of_their_moment() {
    let mut transform = Transform::default();
    transform.scale.set_at(s(1.0), 1.0, true);
    transform.scale.set_at(s(3.0), 3.0, true);
    transform.scale.keyframes[0].easing = crate::animation::Easing::Linear;
    transform.position.set_at(s(2.0), [10.0, -20.0], true);
    transform.crop = crate::Animatable::constant([0.1, 0.0, 0.2, 0.05]);
    transform.zoom_rest = Some(crate::zoom::ZoomRest {
        scale: 1.0,
        position: [0.0, 0.0],
    });
    let baked = transform.baked_at(s(2.0));
    assert_eq!(baked.scale, Animatable::constant(2.0));
    assert_eq!(baked.position, Animatable::constant([10.0, -20.0]));
    assert_eq!(baked.opacity, Animatable::constant(1.0));
    assert_eq!(baked.crop, transform.crop, "the crop is kept");
    assert_eq!(baked.zoom_rest, None, "nothing is zoomed any more");
}

// ---------------------------------------------------------------- split, trim, copy

#[test]
fn split_at_speed_is_exact_at_the_cut_and_within_a_tick_elsewhere() {
    for ppm in [333_333, 2_500_000, 7_000_000] {
        let mut tl = Timeline::with_tracks(1);
        let clip = at_speed(screen(1, 0.5, 6.0, 1.0, 3600.0), Speed::from_ppm(ppm));
        let id = tl.insert_clip(0, clip.clone()).unwrap();
        let cut = s(2.0) + Time(12_345);
        let right = tl.split(&[id], cut).unwrap()[0];
        let (l, r) = (tl.clip(id).unwrap(), tl.clip(right).unwrap());
        assert_eq!(l.source_out(), r.source_in, "{ppm}");
        assert_eq!(r.source_in, clip.source_time(cut));
        assert_eq!(r.speed, clip.speed);
        for k in 0..5_000 {
            let t = clip.start + Time(k * clip.duration.ticks() / 5_000);
            let part = if t < cut { l } else { r };
            let difference = part.source_time(t) - clip.source_time(t);
            assert!(difference.abs() <= Time(1), "{ppm} {k}: {difference:?}");
        }
        assert!(r.source_out() <= clip.source_out());
        check(&tl);
    }
}

#[test]
fn split_never_changes_the_shown_frame() {
    for rate in FrameRate::PRESETS {
        for speed in Speed::STEPS {
            let clip = at_speed(screen(1, 0.0, 0.0, 0.0, 3600.0), speed);
            let clip = Clip {
                start: rate.time_of_frame(7),
                duration: rate.time_of_frame(40),
                source_in: FPS30.time_of_frame(3),
                ..clip
            };
            for cut in [rate.time_of_frame(20), rate.time_of_frame(28) + Time(1_234)] {
                let mut tl = Timeline::with_tracks(1);
                let id = tl.insert_clip(0, clip.clone()).unwrap();
                let right = tl.split(&[id], cut).unwrap()[0];
                let (l, r) = (tl.clip(id).unwrap(), tl.clip(right).unwrap());
                for k in 7..47 {
                    let t = rate.time_of_frame(k);
                    let part = if t < cut { l } else { r };
                    assert_eq!(
                        shown_frame(part.source_time(t)),
                        shown_frame(clip.source_time(t)),
                        "{rate:?} {speed:?} cut {cut:?} frame {k}"
                    );
                }
            }
        }
    }
}

#[test]
fn trims_at_speed_stay_within_the_media() {
    for ppm in [100_000, 333_333, 2_500_000, 10_000_000] {
        let speed = Speed::from_ppm(ppm);
        let mut tl = Timeline::with_tracks(1);
        let id = tl
            .insert_clip(0, at_speed(screen(1, 40.0, 0.5, 3.0, 10.0), speed))
            .unwrap();
        // Back as far as the media allows.
        let start = tl.trim_start(id, Time::ZERO).unwrap();
        let c = tl.clip(id).unwrap();
        assert!(c.source_in >= Time::ZERO, "{ppm}");
        if start > Time::ZERO {
            assert!(
                c.source_time(start - Time(1)) < Time::ZERO,
                "{ppm}: not further"
            );
        }
        // Forward as far as the media allows.
        tl.trim_end(id, s(1_000.0)).unwrap();
        let c = tl.clip(id).unwrap();
        assert!(c.source_out() <= s(10.0), "{ppm}");
        assert!(
            c.source_in + speed.source_len(c.duration + Time(1)) > s(10.0),
            "{ppm}: not further"
        );
        // Trims anywhere in between keep the media bounds and the end or start.
        for k in 0..40 {
            let c = tl.clip(id).unwrap().clone();
            let t = c.start + Time(c.duration.ticks() * (k % 9) / 9) + Time(k * 977);
            if k % 2 == 0 {
                tl.trim_start(id, t - s(1.0)).unwrap();
                assert_eq!(tl.clip(id).unwrap().end(), c.end());
            } else {
                tl.trim_end(id, t + s(1.0)).unwrap();
                assert_eq!(tl.clip(id).unwrap().start, c.start);
            }
            let c = tl.clip(id).unwrap();
            assert!(
                c.source_in >= Time::ZERO && c.source_out() <= s(10.0),
                "{ppm} {k}"
            );
            check(&tl);
        }
    }
}

#[test]
fn trim_start_keeps_the_picture_at_every_time() {
    let mut tl = Timeline::with_tracks(1);
    let clip = at_speed(screen(1, 5.0, 4.0, 3.0, 60.0), x(2.5));
    let id = tl.insert_clip(0, clip.clone()).unwrap();
    for start in [s(6.0) + Time(3), s(4.0), s(5.5)] {
        tl.trim_start(id, start).unwrap();
        let c = tl.clip(id).unwrap();
        for k in 0..100 {
            let t = c.start + Time(k * c.duration.ticks() / 100);
            let difference = c.source_time(t) - clip.source_time(t);
            assert!(difference.abs() <= Time(1), "{start:?} {k}");
        }
        assert_eq!(c.end(), clip.end());
    }
}

#[test]
fn stills_trim_freely_and_keep_their_frame() {
    let mut tl = Timeline::with_tracks(1);
    let still = at_speed(camera(1, 5.0, 2.0, 4.0, 10.0), Speed::STILL);
    let id = tl.insert_clip(0, still).unwrap();
    assert_eq!(
        tl.trim_end(id, s(100.0)).unwrap(),
        s(100.0),
        "beyond the media"
    );
    assert_eq!(tl.trim_start(id, Time::ZERO).unwrap(), Time::ZERO);
    assert_eq!(tl.trim_start(id, s(50.0)).unwrap(), s(50.0));
    assert_eq!(tl.clip(id).unwrap().source_in, s(4.0));
    let right = tl.split(&[id], s(70.0)).unwrap()[0];
    assert_eq!(tl.clip(right).unwrap().source_in, s(4.0));
    assert_eq!(tl.detach_audio(id), Err(EditError::Nothing));
    check(&tl);
}

#[test]
fn copied_ranges_keep_the_mapping_at_speed() {
    let mut tl = Timeline::with_tracks(1);
    let clip = at_speed(screen(1, 1.0, 4.0, 2.0, 60.0), x(2.5));
    tl.insert_clip(0, clip.clone()).unwrap();
    let content = tl.copy_range(s(2.0), s(4.0));
    let (_, part) = &content.clips[0];
    assert_eq!(part.source_in, clip.source_time(s(2.0)));
    assert_eq!(part.speed, clip.speed);
    let pasted = tl.paste(&content, s(10.0), 0).unwrap()[0];
    let copy = tl.clip(pasted).unwrap();
    for k in 0..100 {
        let local = Time(k * s(2.0).ticks() / 100);
        assert_eq!(
            copy.source_time(s(10.0) + local),
            clip.source_time(s(2.0) + local)
        );
    }
    check(&tl);
}

#[test]
fn deleted_ranges_leave_no_clip_across_their_edges() {
    // The first clip ends half a millisecond into the range: too little to split off.
    let half = Time::from_millis(1) / 2;
    let mut tl = Timeline::with_tracks(1);
    tl.insert_clip(
        0,
        Clip {
            duration: s(4.0) + half,
            ..screen(1, 0.0, 0.0, 0.0, 20.0)
        },
    )
    .unwrap();
    tl.insert_clip(
        0,
        Clip {
            start: s(4.0) + half,
            duration: s(2.0) - half,
            ..screen(1, 0.0, 0.0, 10.0, 20.0)
        },
    )
    .unwrap();
    tl.delete_range(s(4.0), s(5.0), None, true).unwrap();
    assert_eq!(layout(&tl, 0), [(0.0, 4.0), (4.0, 5.0)]);
    check(&tl);
}

#[test]
fn deleted_ranges_on_magnetic_tracks_start_where_asked() {
    // The range starts half a millisecond into the recording: its head is dropped, and
    // packing must not pull the rest back over the range's start before it is cut.
    let half = Time::from_millis(1) / 2;
    let mut tl = Timeline::with_tracks(1);
    tl.insert_clip(0, color(0.0, 2.0)).unwrap();
    let rec = tl.insert_clip(0, screen(1, 2.0, 4.0, 0.0, 20.0)).unwrap();
    tl.set_magnetic(0, true).unwrap();
    tl.delete_range(s(2.0) + half, s(4.0), None, true).unwrap();
    assert_eq!(layout(&tl, 0), [(0.0, 2.0), (2.0, 4.0)]);
    assert_eq!(clip_on(&tl, 0, 1).source_in, s(2.0));
    assert_ne!(clip_on(&tl, 0, 1).id, rec, "the part after the range");
    check(&tl);
}

#[test]
fn inserting_checks_the_media_at_speed() {
    let mut tl = Timeline::with_tracks(1);
    let clip = at_speed(screen(1, 0.0, 5.0, 0.0, 10.0), x(2.5));
    assert_eq!(
        tl.insert_clip(0, clip.clone()),
        Err(EditError::SourceTooShort),
        "12.5 s of media needed"
    );
    tl.insert_clip(
        0,
        Clip {
            duration: s(4.0),
            ..clip
        },
    )
    .unwrap();
    // A still never runs out of media.
    let still = at_speed(camera(1, 5.0, 100.0, 9.0, 10.0), Speed::STILL);
    tl.insert_clip(0, still).unwrap();
    check(&tl);
}

// ---------------------------------------------------------------- set_speed

#[test]
fn set_speed_keeps_the_start_and_the_media_range() {
    for factor in [0.1, 0.25, 0.5, 0.75, 1.5, 2.0, 3.0, 10.0] {
        for grid in [None, Some(FPS30)] {
            let mut tl = Timeline::with_tracks(1);
            let id = tl.insert_clip(0, screen(1, 2.0, 6.0, 3.0, 60.0)).unwrap();
            let before = tl.clip(id).unwrap().clone();
            tl.set_speed(&[id], x(factor), grid).unwrap();
            let c = tl.clip(id).unwrap();
            assert_eq!(
                (c.start, c.source_in, c.speed),
                (before.start, before.source_in, x(factor))
            );
            // One frame of the timeline holds `factor` frames of media.
            let limit = c.speed.source_len(frame()) + Time(1);
            let moved = (c.source_out() - before.source_out()).abs();
            assert!(moved <= limit, "{factor} {grid:?}: {moved:?}");
            assert!(c.source_out() <= s(60.0));
            if grid.is_some() {
                assert_eq!(FPS30.snap_floor(c.end()), c.end(), "{factor}: whole frames");
            }
            check(&tl);
        }
    }
}

#[test]
fn set_speed_ripples_later_clips_and_keeps_gaps() {
    let mut tl = Timeline::with_tracks(2);
    let a = tl.insert_clip(0, screen(1, 0.0, 4.0, 0.0, 60.0)).unwrap();
    tl.insert_clip(0, color(4.0, 2.0)).unwrap();
    tl.insert_clip(0, color(8.0, 1.0)).unwrap();
    tl.insert_clip(1, color(5.0, 2.0)).unwrap();
    tl.set_speed(&[a], x(2.0), None).unwrap();
    assert_eq!(layout(&tl, 0), [(0.0, 2.0), (2.0, 4.0), (6.0, 7.0)]);
    assert_eq!(layout(&tl, 1), [(5.0, 7.0)], "other tracks stay");
    tl.set_speed(&[a], x(0.5), None).unwrap();
    assert_eq!(layout(&tl, 0), [(0.0, 8.0), (8.0, 10.0), (12.0, 13.0)]);
    check(&tl);
}

#[test]
fn set_speed_on_several_clips_of_one_track() {
    let mut tl = Timeline::with_tracks(1);
    let a = tl.insert_clip(0, screen(1, 0.0, 2.0, 0.0, 60.0)).unwrap();
    let b = tl.insert_clip(0, screen(1, 2.0, 2.0, 10.0, 60.0)).unwrap();
    tl.insert_clip(0, color(5.0, 1.0)).unwrap();
    tl.set_speed(&[a, b], x(2.0), None).unwrap();
    assert_eq!(layout(&tl, 0), [(0.0, 1.0), (1.0, 2.0), (3.0, 4.0)]);
    assert_eq!(tl.clip(b).unwrap().source_in, s(10.0));
    check(&tl);
}

#[test]
fn set_speed_on_a_magnetic_track() {
    let mut tl = Timeline::with_tracks(1);
    let a = tl.insert_clip(0, screen(1, 0.0, 4.0, 0.0, 60.0)).unwrap();
    tl.insert_clip(0, color(4.0, 2.0)).unwrap();
    tl.set_magnetic(0, true).unwrap();
    tl.set_speed(&[a], x(4.0), Some(FPS30)).unwrap();
    assert_eq!(layout(&tl, 0), [(0.0, 1.0), (1.0, 3.0)]);
    check(&tl);
}

#[test]
fn set_speed_keeps_keyframes_on_their_content() {
    let mut tl = Timeline::with_tracks(1);
    let mut clip = screen(1, 1.0, 6.0, 2.0, 60.0);
    clip.transform.scale.set_at(s(1.0), 1.0, true);
    clip.transform.scale.set_at(s(3.0), 2.0, true);
    clip.audio.volume.set_at(s(4.5), 0.5, true);
    let id = tl.insert_clip(0, clip.clone()).unwrap();
    let source_times = |c: &Clip| -> Vec<Time> {
        c.transform
            .scale
            .keyframes
            .iter()
            .chain(&c.audio.volume.keyframes)
            .map(|k| c.source_time(c.start + k.time))
            .collect()
    };
    let original = source_times(&clip);
    let mut before = original.clone();
    for factor in [2.0, 0.3, 7.0, 1.0] {
        tl.set_speed(&[id], x(factor), Some(FPS30)).unwrap();
        let c = tl.clip(id).unwrap();
        let after = source_times(c);
        // Each change moves a keyframe by less than a tick of the timeline.
        for (after, before) in after.iter().zip(&before) {
            let moved = (*after - *before).abs();
            assert!(
                moved <= c.speed.source_len(Time(1)) + Time(1),
                "{factor}: {moved:?}"
            );
        }
        for (after, original) in after.iter().zip(&original) {
            assert!((*after - *original).abs() <= frame(), "{factor}");
        }
        // The values follow the content.
        assert_eq!(c.transform.scale.keyframes[1].value, 2.0);
        before = after;
    }
}

#[test]
fn set_speed_keeps_fade_and_transition_lengths() {
    let mut tl = Timeline::with_tracks(1);
    let mut clip = screen(1, 0.0, 6.0, 0.0, 60.0);
    clip.audio.fade_in = s(0.5);
    clip.audio.fade_out = s(0.25);
    let id = tl.insert_clip(0, clip).unwrap();
    tl.set_transition(id, Edge::Start, fade(1.0)).unwrap();
    tl.set_transition(id, Edge::End, fade(0.5)).unwrap();
    tl.set_speed(&[id], x(2.0), None).unwrap();
    let c = tl.clip(id).unwrap();
    assert_eq!(c.duration, s(3.0));
    assert_eq!((c.audio.fade_in, c.audio.fade_out), (s(0.5), s(0.25)));
    assert_eq!(c.transitions.start, fade(1.0));
    assert_eq!(c.transitions.end, fade(0.5));
    // Too short for them: refitted like after a trim.
    tl.set_speed(&[id], x(10.0), None).unwrap();
    let c = tl.clip(id).unwrap();
    let total = c.transitions.start.unwrap().duration + c.transitions.end.unwrap().duration;
    assert!(total <= c.duration);
    check(&tl);
}

#[test]
fn set_speed_skips_what_cannot_change_speed() {
    let mut tl = Timeline::with_tracks(2);
    let colored = tl.insert_clip(0, color(0.0, 2.0)).unwrap();
    let note = tl.insert_clip(0, callout(3.0, 2.0)).unwrap();
    let image = tl.insert_clip(0, picture(6.0, 2.0)).unwrap();
    let still = tl
        .insert_clip(0, at_speed(camera(1, 9.0, 2.0, 1.0, 10.0), Speed::STILL))
        .unwrap();
    let rec = tl.insert_clip(1, screen(1, 0.0, 4.0, 0.0, 10.0)).unwrap();
    let before = tl.clone();
    for id in [colored, note, image, still] {
        assert_eq!(tl.set_speed(&[id], x(2.0), None), Err(EditError::Nothing));
    }
    assert_eq!(tl, before);
    assert_eq!(
        tl.set_speed(&[rec], Speed::STILL, None),
        Err(EditError::SpeedOutOfRange)
    );
    // Mixed selections change only what can change.
    tl.set_speed(&[colored, rec], x(2.0), None).unwrap();
    assert_eq!(tl.clip(rec).unwrap().duration, s(2.0));
    assert_eq!(tl.clip(colored).unwrap(), before.clip(colored).unwrap());
    tl.tracks[1].locked = true;
    assert_eq!(tl.set_speed(&[rec], x(1.0), None), Err(EditError::Locked));
}

#[test]
fn speed_round_trips() {
    let mut base = Timeline::with_tracks(1);
    let id = base.insert_clip(0, screen(1, 0.0, 6.1, 1.0, 60.0)).unwrap();
    base.insert_clip(0, color(6.1, 1.0)).unwrap();
    // Within one interaction every step is applied to the project as it began: going
    // back to the start speed restores it exactly.
    for steps in [[2.0, 3.0, 1.0], [0.1, 10.0, 1.0], [1.5, 1.25, 1.0]] {
        let mut tl = base.clone();
        for step in steps {
            tl = base.clone();
            let _ = tl.set_speed(&[id], x(step), Some(FPS30));
        }
        assert_eq!(tl, base);
    }
    // Separate edits drift by at most one frame, or by half a frame of the media per
    // frame of the timeline above 2× (snapping the faster clip to the frame grid
    // drops or adds up to half a timeline frame, which holds `speed` media frames).
    // A clip that plays to the end of its media cannot round up there: its end steps
    // back onto the grid inside the media, which drops up to one timeline frame at the
    // faster speed (less than `speed` frames).
    for rate in FrameRate::PRESETS {
        for frames in 30..240 {
            let length = rate.time_of_frame(frames);
            let mut base = Timeline::with_tracks(1);
            let id = base
                .insert_clip(
                    0,
                    Clip {
                        duration: length,
                        source_len: Some(length),
                        ..screen(1, 0.0, 1.0, 0.0, 1.0)
                    },
                )
                .unwrap();
            for speed in Speed::STEPS {
                let mut tl = base.clone();
                let _ = tl.set_speed(&[id], speed, Some(rate));
                let _ = tl.set_speed(&[id], Speed::NORMAL, Some(rate));
                let drift = (tl.clip(id).unwrap().duration - length).abs();
                let frames = speed.factor().ceil().max(2.0) as i64 - 1;
                assert!(
                    drift <= rate.frame_duration() * frames,
                    "{rate:?} {speed:?} {length:?}: {drift:?}"
                );
                check(&tl);
            }
        }
    }
    for rate in FrameRate::PRESETS {
        let mut base = Timeline::with_tracks(1);
        let length = rate.time_of_frame(183);
        let id = base
            .insert_clip(
                0,
                Clip {
                    duration: length,
                    ..screen(1, 0.0, 1.0, 1.0, 60.0)
                },
            )
            .unwrap();
        for speed in Speed::STEPS {
            let mut tl = base.clone();
            let _ = tl.set_speed(&[id], speed, Some(rate));
            let _ = tl.set_speed(&[id], Speed::NORMAL, Some(rate));
            let drift = (tl.clip(id).unwrap().duration - length).abs();
            let frames = (speed.factor() / 2.0).ceil().max(1.0) as i64;
            assert!(
                drift <= rate.frame_duration() * frames,
                "{rate:?} {speed:?}: {drift:?}"
            );
            check(&tl);
        }
    }
    // Without a grid the media range stays to the tick (a timeline tick holds `speed`
    // media ticks, so faster speeds keep it to within less than that).
    for speed in Speed::STEPS {
        let mut tl = base.clone();
        let _ = tl.set_speed(&[id], speed, None);
        let c = tl.clip(id).unwrap();
        let moved = c.source_span() - s(6.1);
        assert!(
            moved >= Time::ZERO && moved <= speed.source_len(Time(1)),
            "{speed:?}: {moved:?}"
        );
    }
}

#[test]
fn set_speed_never_reads_past_the_media() {
    for rate in [None, Some(FPS30), Some(FrameRate::FPS_29_97)] {
        for speed in Speed::STEPS {
            let mut tl = Timeline::with_tracks(1);
            let id = tl.insert_clip(0, screen(1, 0.0, 10.0, 0.0, 10.0)).unwrap();
            let _ = tl.set_speed(&[id], speed, rate);
            assert!(tl.clip(id).unwrap().source_out() <= s(10.0), "{speed:?}");
            check(&tl);
        }
    }
}

// ---------------------------------------------------------------- retime_edge

#[test]
fn retiming_the_end_edge_ripples_the_group() {
    let mut tl = Timeline::with_tracks(2);
    let rec = tl.insert_clip(0, screen(1, 1.0, 4.0, 2.0, 60.0)).unwrap();
    tl.insert_clip(0, color(5.0, 2.0)).unwrap();
    tl.insert_clip(0, color(9.0, 1.0)).unwrap();
    let mic = tl
        .insert_clip(1, microphone(1, 1.0, 4.0, 2.0, 60.0))
        .unwrap();
    tl.insert_clip(1, microphone(1, 5.0, 1.0, 6.0, 60.0))
        .unwrap();
    assert_eq!(tl.linked_partners(&[rec]), [mic]);
    assert_eq!(
        tl.retime_edge(&[rec, mic], Edge::End, s(3.0)).unwrap(),
        s(3.0)
    );
    let (r, m) = (tl.clip(rec).unwrap(), tl.clip(mic).unwrap());
    assert_eq!(r.speed, x(2.0));
    assert_eq!((r.start, r.duration, r.source_in), (s(1.0), s(2.0), s(2.0)));
    assert_eq!(
        (m.start, m.duration, m.source_in, m.speed),
        (r.start, r.duration, r.source_in, r.speed),
        "the group stays identical"
    );
    assert_eq!(layout(&tl, 0), [(1.0, 3.0), (3.0, 5.0), (7.0, 8.0)]);
    assert_eq!(layout(&tl, 1), [(1.0, 3.0), (3.0, 4.0)]);
    // Slower again, past the next clip: it moves along.
    assert_eq!(
        tl.retime_edge(&[rec, mic], Edge::End, s(9.0)).unwrap(),
        s(9.0)
    );
    assert_eq!(layout(&tl, 0), [(1.0, 9.0), (9.0, 11.0), (13.0, 14.0)]);
    assert_eq!(tl.clip(rec).unwrap().speed, x(0.5));
    check(&tl);
}

#[test]
fn retiming_the_start_edge_is_bounded() {
    let mut tl = Timeline::with_tracks(1);
    tl.insert_clip(0, color(0.0, 2.0)).unwrap();
    let rec = tl.insert_clip(0, screen(1, 3.0, 4.0, 2.0, 60.0)).unwrap();
    tl.insert_clip(0, color(8.0, 1.0)).unwrap();
    // The previous clip ends at 2 s.
    assert_eq!(tl.retime_edge(&[rec], Edge::Start, s(1.0)).unwrap(), s(2.0));
    let r = tl.clip(rec).unwrap();
    assert_eq!((r.start, r.end(), r.source_in), (s(2.0), s(7.0), s(2.0)));
    assert_eq!(r.speed, x(0.8));
    assert!(r.source_out() <= s(6.0));
    assert_eq!(tl.retime_edge(&[rec], Edge::Start, s(6.0)).unwrap(), s(6.0));
    let r = tl.clip(rec).unwrap();
    assert_eq!((r.end(), r.speed), (s(7.0), x(4.0)));
    assert_eq!(layout(&tl, 0), [(0.0, 2.0), (6.0, 7.0), (8.0, 9.0)]);
    check(&tl);
}

#[test]
fn retiming_the_start_edge_on_a_magnetic_track_ripples() {
    // Packing keeps the start, so the length changes at the end and later clips move.
    let mut tl = Timeline::with_tracks(1);
    tl.insert_clip(0, color(0.0, 1.0)).unwrap();
    let rec = tl.insert_clip(0, screen(1, 1.0, 1.0, 10.0, 60.0)).unwrap();
    tl.insert_clip(0, color(2.0, 1.0)).unwrap();
    tl.set_magnetic(0, true).unwrap();
    let order = ids(&tl, 0);
    assert_eq!(tl.retime_edge(&[rec], Edge::Start, s(0.5)).unwrap(), s(1.0));
    assert_eq!(layout(&tl, 0), [(0.0, 1.0), (1.0, 2.5), (2.5, 3.5)]);
    let r = tl.clip(rec).unwrap();
    assert_eq!(r.source_in, s(10.0));
    assert!(r.source_out() <= s(11.0) && r.source_out() > s(11.0) - frame());
    assert_eq!(tl.retime_edge(&[rec], Edge::Start, s(2.0)).unwrap(), s(1.0));
    assert_eq!(layout(&tl, 0), [(0.0, 1.0), (1.0, 1.5), (1.5, 2.5)]);
    assert_eq!(ids(&tl, 0), order, "no clip passes another");
    // The last clip's start dragged before both others.
    let mut tl = Timeline::with_tracks(1);
    tl.insert_clip(0, color(0.0, 1.0)).unwrap();
    tl.insert_clip(0, color(1.0, 1.0)).unwrap();
    let rec = tl.insert_clip(0, screen(1, 2.0, 1.0, 10.0, 60.0)).unwrap();
    tl.set_magnetic(0, true).unwrap();
    let order = ids(&tl, 0);
    assert_eq!(tl.retime_edge(&[rec], Edge::Start, s(0.5)).unwrap(), s(2.0));
    assert_eq!(ids(&tl, 0), order);
    assert_eq!(layout(&tl, 0), [(0.0, 1.0), (1.0, 2.0), (2.0, 4.5)]);
    check(&tl);
}

#[test]
fn retiming_the_start_edge_keeps_a_group_across_magnetic_tracks_in_sync() {
    let mut tl = Timeline::with_tracks(2);
    tl.insert_clip(0, color(0.0, 2.0)).unwrap();
    let rec = tl.insert_clip(0, screen(1, 2.0, 4.0, 3.0, 60.0)).unwrap();
    tl.insert_clip(0, color(7.0, 1.0)).unwrap();
    tl.insert_clip(1, microphone(5, 0.0, 2.0, 0.0, 60.0))
        .unwrap();
    let mic = tl
        .insert_clip(1, microphone(1, 2.0, 4.0, 3.0, 60.0))
        .unwrap();
    tl.insert_clip(1, microphone(5, 6.0, 1.0, 9.0, 60.0))
        .unwrap();
    tl.set_magnetic(1, true).unwrap();
    assert_eq!(tl.linked_partners(&[rec]), [mic]);
    assert_eq!(
        tl.retime_edge(&[rec, mic], Edge::Start, s(3.0)).unwrap(),
        s(2.0)
    );
    let (r, m) = (tl.clip(rec).unwrap(), tl.clip(mic).unwrap());
    assert_eq!((r.start, r.end(), r.speed), (s(2.0), s(5.0), x(4.0 / 3.0)));
    assert_eq!(
        (m.start, m.duration, m.source_in, m.speed),
        (r.start, r.duration, r.source_in, r.speed),
        "the group stays in sync"
    );
    assert_eq!(layout(&tl, 0), [(0.0, 2.0), (2.0, 5.0), (6.0, 7.0)]);
    assert_eq!(layout(&tl, 1), [(0.0, 2.0), (2.0, 5.0), (5.0, 6.0)]);
    check(&tl);
}

#[test]
fn retiming_clamps_to_the_speed_range() {
    let mut tl = Timeline::with_tracks(1);
    let rec = tl.insert_clip(0, screen(1, 1.0, 4.0, 2.0, 60.0)).unwrap();
    // 4 s of media take at least 0.4 s and at most 40 s.
    assert_eq!(tl.retime_edge(&[rec], Edge::End, s(1.1)).unwrap(), s(1.4));
    assert_eq!(tl.clip(rec).unwrap().speed, Speed::MAX);
    assert_eq!(
        tl.retime_edge(&[rec], Edge::End, s(100.0)).unwrap(),
        s(41.0)
    );
    assert_eq!(tl.clip(rec).unwrap().speed, Speed::MIN);
    assert_eq!(tl.retime_edge(&[rec], Edge::Start, s(0.0)).unwrap(), s(1.0));
    assert_eq!(
        tl.retime_edge(&[rec], Edge::Start, s(41.0)).unwrap(),
        s(40.6)
    );
    assert_eq!(tl.clip(rec).unwrap().speed, Speed::MAX);
    for t in [1.3, 2.7, 5.0, 33.3] {
        tl.retime_edge(&[rec], Edge::End, s(t)).unwrap();
        assert!(
            tl.clip(rec).unwrap().source_out() <= s(6.0),
            "never more media"
        );
    }
    check(&tl);
}

#[test]
fn retiming_needs_a_clip_that_can_change_speed() {
    let mut tl = Timeline::with_tracks(1);
    let colored = tl.insert_clip(0, color(0.0, 2.0)).unwrap();
    let still = tl
        .insert_clip(0, at_speed(camera(1, 3.0, 2.0, 1.0, 10.0), Speed::STILL))
        .unwrap();
    for id in [colored, still] {
        assert_eq!(
            tl.retime_edge(&[id], Edge::End, s(9.0)),
            Err(EditError::Nothing)
        );
    }
    assert_eq!(
        tl.retime_edge(&[], Edge::End, s(9.0)),
        Err(EditError::Nothing)
    );
}

// ---------------------------------------------------------------- media edges, extend

#[test]
fn media_edges_follow_the_speed() {
    let mut tl = Timeline::with_tracks(1);
    let rec = tl
        .insert_clip(0, at_speed(screen(1, 10.0, 4.0, 2.0, 30.0), x(2.0)))
        .unwrap();
    assert_eq!(tl.media_edges(rec), Some((s(9.0), s(24.0))));
    let still = tl
        .insert_clip(0, at_speed(camera(1, 30.0, 2.0, 1.0, 30.0), Speed::STILL))
        .unwrap();
    let colored = tl.insert_clip(0, color(40.0, 1.0)).unwrap();
    assert_eq!(tl.media_edges(still), None);
    assert_eq!(tl.media_edges(colored), None);
}

#[test]
fn extending_inside_the_media_is_a_trim() {
    let mut tl = Timeline::with_tracks(1);
    let rec = tl.insert_clip(0, screen(1, 2.0, 4.0, 1.0, 10.0)).unwrap();
    assert_eq!(
        tl.extend_edge(rec, Edge::End, s(8.0), FPS30).unwrap(),
        s(8.0)
    );
    assert_eq!(
        tl.extend_edge(rec, Edge::Start, s(1.5), FPS30).unwrap(),
        s(1.5)
    );
    assert_eq!(tl.tracks[0].clips.len(), 1);
    assert_eq!(tl.clip(rec).unwrap().source_in, s(0.5));
    check(&tl);
}

#[test]
fn dragging_the_start_of_a_hand_edited_source_clock_keeps_the_clip() {
    // Media read from 10 s before its start, as only a hand-edited file holds it: no
    // media lies before the clip's start, so a drag of its start edge does not push
    // that edge 10 s on (which shrank the clip to its shortest length).
    let json = r#"{ "version": 2,
        "settings": { "canvas": [1280, 720], "frame_rate": { "num": 30, "den": 1 },
                      "sample_rate": 48000, "background": [0, 0, 0, 255] },
        "media": [], "timeline": { "tracks": [ { "id": 1, "clips": [
            { "id": 2, "start": 7056000000, "duration": 1411200000,
              "source": { "Media": { "media": 1, "video_stream": 0, "audio_stream": 1 } },
              "source_in": -7056000000, "source_len": 14112000000 } ] } ] } }"#;
    let loaded = crate::Project::from_json(json, None).unwrap().timeline;
    let id = loaded.tracks[0].clips[0].id;
    assert_eq!(loaded.clip(id).unwrap().source_in, s(-10.0));
    assert_eq!(loaded.media_edges(id), Some((s(10.0), s(40.0))));
    for t in [10.5, 11.0] {
        let mut tl = loaded.clone();
        assert_eq!(tl.extend_edge(id, Edge::Start, s(t), FPS30), Ok(s(t)));
        let clip = tl.clip(id).unwrap();
        assert_eq!((clip.start, clip.end()), (s(t), s(12.0)), "{t}");
        check(&tl);
    }
    // Before its start the clip holds the frame it starts with, as for media that
    // starts there.
    let mut tl = loaded.clone();
    assert_eq!(tl.extend_edge(id, Edge::Start, s(9.0), FPS30), Ok(s(9.0)));
    assert_eq!(layout(&tl, 0), [(9.0, 10.0), (10.0, 12.0)]);
    assert_eq!(tl.clip(id).unwrap().duration, s(2.0));
    check(&tl);
}

#[test]
fn extending_beyond_the_media_holds_the_edge_frame() {
    let mut tl = Timeline::with_tracks(1);
    let rec = tl.insert_clip(0, screen(1, 5.0, 4.0, 2.0, 10.0)).unwrap();
    tl.set_transition(rec, Edge::Start, fade(0.5)).unwrap();
    tl.set_transition(rec, Edge::End, fade(1.0)).unwrap();
    // The media ends 8 s after the in point: at 13 s.
    assert_eq!(
        tl.extend_edge(rec, Edge::End, s(15.0), FPS30).unwrap(),
        s(15.0)
    );
    assert_eq!(layout(&tl, 0), [(5.0, 13.0), (13.0, 15.0)]);
    let (clip, still) = (clip_on(&tl, 0, 0), clip_on(&tl, 0, 1));
    assert!(still.is_still() && !still.source.has_audio() && still.source.has_video());
    assert_eq!(still.source_in, clip.edge_frame(Edge::End, FPS30));
    assert_eq!(still.source_in, s(10.0) - frame());
    assert_eq!(
        still.transitions.end,
        fade(1.0),
        "the fade-out moves to the still"
    );
    assert_eq!(clip.transitions.end, None);
    // And at the start: the media begins 2 s before the clip.
    assert_eq!(
        tl.extend_edge(rec, Edge::Start, s(1.0), FPS30).unwrap(),
        s(1.0)
    );
    assert_eq!(layout(&tl, 0), [(1.0, 3.0), (3.0, 13.0), (13.0, 15.0)]);
    let (still, clip) = (clip_on(&tl, 0, 0), clip_on(&tl, 0, 1));
    assert_eq!((still.source_in, clip.source_in), (Time::ZERO, Time::ZERO));
    assert_eq!(still.transitions.start, fade(0.5));
    assert_eq!(clip.transitions.start, None);
    check(&tl);
}

#[test]
fn extending_at_speed_holds_the_last_shown_frame() {
    let mut tl = Timeline::with_tracks(1);
    let rec = tl
        .insert_clip(0, at_speed(screen(1, 0.0, 1.0, 0.0, 10.0), x(10.0)))
        .unwrap();
    // 10 s of media at 10×: it ends at 1 s.
    tl.extend_edge(rec, Edge::End, s(2.0), FPS30).unwrap();
    let still = clip_on(&tl, 0, 1);
    assert_eq!(
        still.source_in,
        s(10.0) - frame() * 10,
        "not the instant before the end"
    );
    check(&tl);
}

#[test]
fn extending_is_bounded_by_the_neighbour() {
    let mut tl = Timeline::with_tracks(1);
    let rec = tl.insert_clip(0, screen(1, 5.0, 4.0, 2.0, 10.0)).unwrap();
    tl.insert_clip(0, color(14.0, 1.0)).unwrap();
    assert_eq!(
        tl.extend_edge(rec, Edge::End, s(20.0), FPS30).unwrap(),
        s(14.0)
    );
    assert_eq!(layout(&tl, 0), [(5.0, 13.0), (13.0, 14.0), (14.0, 15.0)]);
    // A neighbour before the media end: a plain trim.
    let mut tl = Timeline::with_tracks(1);
    let rec = tl.insert_clip(0, screen(1, 5.0, 4.0, 2.0, 10.0)).unwrap();
    tl.insert_clip(0, color(12.0, 1.0)).unwrap();
    assert_eq!(
        tl.extend_edge(rec, Edge::End, s(20.0), FPS30).unwrap(),
        s(12.0)
    );
    assert_eq!(layout(&tl, 0), [(5.0, 12.0), (12.0, 13.0)]);
    // Audio without picture is only trimmed.
    let mut tl = Timeline::with_tracks(1);
    let mic = tl
        .insert_clip(0, microphone(1, 0.0, 4.0, 0.0, 10.0))
        .unwrap();
    assert_eq!(
        tl.extend_edge(mic, Edge::End, s(20.0), FPS30).unwrap(),
        s(10.0)
    );
    assert_eq!(tl.tracks[0].clips.len(), 1);
    check(&tl);
}

#[test]
fn extending_on_a_magnetic_track_packs() {
    let mut tl = Timeline::with_tracks(1);
    let rec = tl.insert_clip(0, screen(1, 0.0, 4.0, 0.0, 5.0)).unwrap();
    tl.insert_clip(0, color(4.0, 2.0)).unwrap();
    tl.set_magnetic(0, true).unwrap();
    assert_eq!(
        tl.extend_edge(rec, Edge::End, s(7.0), FPS30).unwrap(),
        s(7.0)
    );
    assert_eq!(layout(&tl, 0), [(0.0, 5.0), (5.0, 7.0), (7.0, 9.0)]);
    assert!(clip_on(&tl, 0, 1).is_still());
    check(&tl);
}

#[test]
fn extending_a_start_on_a_magnetic_track_keeps_the_order() {
    // The recording's media begins 2.5 s before its in point; dragged to 0.2 s, its
    // start passes both clips before it, but packing keeps it in its place.
    let mut tl = Timeline::with_tracks(1);
    let a = tl.insert_clip(0, color(0.0, 1.0)).unwrap();
    let b = tl.insert_clip(0, color(1.0, 2.0)).unwrap();
    let rec = tl.insert_clip(0, screen(1, 3.0, 2.0, 2.5, 10.0)).unwrap();
    tl.set_magnetic(0, true).unwrap();
    assert_eq!(
        tl.extend_edge(rec, Edge::Start, s(0.2), FPS30).unwrap(),
        s(3.0),
        "where the still really starts"
    );
    let order = ids(&tl, 0);
    assert_eq!([order[0], order[1], order[3]], [a, b, rec]);
    assert!(clip_on(&tl, 0, 2).is_still());
    assert_eq!(layout(&tl, 0)[2..], [(3.0, 3.3), (3.3, 7.8)]);
    assert_eq!(tl.clip(rec).unwrap().source_in, Time::ZERO);
    check(&tl);
}

// ---------------------------------------------------------------- freeze frame

/// The scenario of a recording edit: the screen (video with system audio, 2×) on
/// track 0, the microphone of the same file (2×, in sync) on track 1, the webcam on
/// track 2, music on track 3, a callout crossing 4 s on track 4, a later callout on
/// track 5 and a marker at 8 s.
fn recording_edit() -> Timeline {
    let mut tl = Timeline::with_tracks(6);
    let mut rec = at_speed(screen(1, 0.0, 10.0, 0.0, 20.0), x(2.0));
    rec.transform.scale.set_at(s(2.0), 1.0, true);
    rec.transform.scale.set_at(s(6.0), 2.0, true);
    rec.transform.scale.keyframes[0].easing = crate::animation::Easing::Linear;
    rec.cursor.clicks = Some(ClickRings::default());
    rec.effects.freeze = Some(FreezeRegion::default());
    tl.insert_clip(0, rec).unwrap();
    tl.insert_clip(1, at_speed(microphone(1, 0.0, 10.0, 0.0, 20.0), x(2.0)))
        .unwrap();
    tl.insert_clip(2, camera(2, 0.0, 10.0, 0.0, 20.0)).unwrap();
    tl.insert_clip(3, microphone(3, 0.0, 20.0, 0.0, 60.0))
        .unwrap();
    tl.insert_clip(4, callout(2.0, 4.0)).unwrap();
    tl.insert_clip(5, callout(7.0, 1.0)).unwrap();
    tl.add_marker(s(8.0), "later");
    tl
}

#[test]
fn freeze_frame_keeps_every_track_in_sync() {
    let mut tl = recording_edit();
    let before = tl.clone();
    let stills = tl.freeze_frame(s(4.0), s(2.0)).unwrap();
    assert_eq!(stills.len(), 2);
    assert_eq!(layout(&tl, 0), [(0.0, 4.0), (4.0, 6.0), (6.0, 12.0)]);
    assert_eq!(
        layout(&tl, 1),
        [(0.0, 4.0), (6.0, 12.0)],
        "the microphone pauses"
    );
    assert_eq!(layout(&tl, 2), [(0.0, 4.0), (4.0, 6.0), (6.0, 12.0)]);
    assert_eq!(layout(&tl, 3), [(0.0, 20.0)], "music keeps playing");
    assert_eq!(
        layout(&tl, 4),
        [(2.0, 8.0)],
        "the crossing callout stretches"
    );
    assert_eq!(layout(&tl, 5), [(9.0, 10.0)]);
    assert_eq!(tl.markers[0].time, s(10.0));
    // The parts after the still continue where the picture stopped.
    assert_eq!(clip_on(&tl, 0, 2).source_in, s(8.0));
    assert_eq!(clip_on(&tl, 1, 1).source_in, s(8.0));
    assert_eq!(clip_on(&tl, 2, 2).source_in, s(4.0));

    let original = &before.tracks[0].clips[0];
    let still = tl.clip(stills[0]).unwrap();
    assert_eq!(tl.find(stills[0]).unwrap().track, 0);
    assert!(still.is_still());
    assert_eq!(
        still.source_in,
        original.source_time(s(4.0)),
        "the playhead's frame"
    );
    assert!(!still.source.has_audio() && still.source.has_video());
    assert_eq!(
        still.transform,
        original.transform.baked_at(s(4.0) - original.start)
    );
    assert!(!still.transform.scale.is_animated());
    assert_eq!(still.transform.scale.value, 1.5);
    assert_eq!(still.cursor, original.cursor);
    assert_eq!(still.effects, original.effects, "the freeze region is kept");
    assert!(still.transitions.is_empty());
    assert_eq!(still.audio, AudioProps::default());
    let webcam = tl.clip(stills[1]).unwrap();
    assert_eq!(tl.find(stills[1]).unwrap().track, 2);
    assert_eq!(webcam.source_in, s(4.0));
    check(&tl);
}

#[test]
fn freezing_at_a_clip_start_does_not_split() {
    let mut tl = Timeline::with_tracks(1);
    tl.insert_clip(0, screen(1, 0.0, 4.0, 0.0, 20.0)).unwrap();
    let b = tl.insert_clip(0, screen(1, 4.0, 4.0, 10.0, 20.0)).unwrap();
    let stills = tl.freeze_frame(s(4.0), s(1.0)).unwrap();
    assert_eq!(layout(&tl, 0), [(0.0, 4.0), (4.0, 5.0), (5.0, 9.0)]);
    assert_eq!(tl.clip(stills[0]).unwrap().source_in, s(10.0));
    assert_eq!(tl.clip(b).unwrap().source_in, s(10.0));
    check(&tl);
}

/// Puts a color starting at `start` onto a new last track: a clip edge that keeps a
/// freeze within a sliver of another edge from going in at that edge, so the sliver
/// is dropped (see `Timeline::freeze_point`).
fn edge_on_new_track(tl: &mut Timeline, start: Time) {
    let track = tl.tracks.len();
    tl.add_track(track);
    let mut colored = color(0.0, 1.0);
    colored.start = start;
    tl.insert_clip(track, colored).unwrap();
}

#[test]
fn freezing_drops_sub_millisecond_leftovers() {
    // Just before the end: the tiny rest is dropped, not split off.
    let mut tl = Timeline::with_tracks(2);
    tl.insert_clip(0, screen(1, 0.0, 4.0, 0.0, 20.0)).unwrap();
    tl.insert_clip(1, microphone(1, 0.0, 4.0, 0.0, 20.0))
        .unwrap();
    let at = s(4.0) - Time(100);
    edge_on_new_track(&mut tl, s(4.0) - Time(50));
    tl.freeze_frame(at, s(1.0)).unwrap();
    assert_eq!(tl.tracks[0].clips.len(), 2);
    assert_eq!(clip_on(&tl, 0, 0).end(), at);
    assert_eq!(clip_on(&tl, 0, 1).start, at);
    assert_eq!(clip_on(&tl, 1, 0).end(), at);
    check(&tl);
    // Just after the start: the tiny head is dropped, the rest follows the still.
    let mut tl = Timeline::with_tracks(1);
    tl.insert_clip(0, screen(1, 0.0, 4.0, 0.0, 20.0)).unwrap();
    let at = Time(100);
    edge_on_new_track(&mut tl, Time(50));
    tl.freeze_frame(at, s(1.0)).unwrap();
    assert_eq!(tl.tracks[0].clips.len(), 2);
    let (still, rest) = (clip_on(&tl, 0, 0), clip_on(&tl, 0, 1));
    assert_eq!((still.start, still.end()), (at, at + s(1.0)));
    assert_eq!((rest.start, rest.end()), (at + s(1.0), s(5.0)));
    assert_eq!(rest.source_in, at);
    check(&tl);
}

#[test]
fn freezing_on_magnetic_tracks_drops_sub_millisecond_leftovers() {
    // Half a millisecond into the recording: the still goes before the rest of it,
    // where packing puts the cut.
    let half = Time::from_millis(1) / 2;
    let mut tl = Timeline::with_tracks(1);
    tl.insert_clip(0, color(0.0, 2.0)).unwrap();
    let rec = tl.insert_clip(0, screen(1, 2.0, 4.0, 0.0, 20.0)).unwrap();
    tl.set_magnetic(0, true).unwrap();
    edge_on_new_track(&mut tl, s(2.0) + half / 2);
    let stills = tl.freeze_frame(s(2.0) + half, s(1.0)).unwrap();
    assert_eq!(ids(&tl, 0)[1..], [stills[0], rec]);
    assert_eq!(layout(&tl, 0)[..2], [(0.0, 2.0), (2.0, 3.0)]);
    let r = tl.clip(rec).unwrap();
    assert_eq!(
        (r.start, r.end(), r.source_in),
        (s(3.0), s(7.0) - half, half)
    );
    check(&tl);
    // A tiny head on a magnetic track next to a webcam on a normal one: both stills
    // come first, and they stay linked although packing moved one of them.
    let mut tl = Timeline::with_tracks(2);
    tl.insert_clip(0, screen(1, 0.0, 4.0, 0.0, 20.0)).unwrap();
    tl.insert_clip(0, screen(1, 4.0, 4.0, 10.0, 20.0)).unwrap();
    tl.set_magnetic(0, true).unwrap();
    tl.insert_clip(1, camera(2, 0.0, 8.0, 0.0, 20.0)).unwrap();
    let at = Time(100);
    edge_on_new_track(&mut tl, Time(50));
    let stills = tl.freeze_frame(at, s(1.0)).unwrap();
    assert_eq!(ids(&tl, 0)[0], stills[0]);
    assert_eq!(ids(&tl, 1)[0], stills[1]);
    let (packed, webcam) = (tl.clip(stills[0]).unwrap(), tl.clip(stills[1]).unwrap());
    assert_eq!((packed.start, packed.end()), (Time::ZERO, s(1.0)));
    assert_eq!((webcam.start, webcam.end()), (at, at + s(1.0)));
    assert_eq!(clip_on(&tl, 0, 1).end(), s(5.0) - at);
    tl.set_still_length(stills[1], s(2.0)).unwrap();
    for id in &stills {
        assert_eq!(tl.clip(*id).unwrap().duration, s(2.0));
    }
    check(&tl);
}

#[test]
fn freezing_at_a_cross_faded_cut_hands_the_transition_to_the_still() {
    let mut tl = Timeline::with_tracks(1);
    let a = tl.insert_clip(0, screen(1, 0.0, 4.0, 0.0, 20.0)).unwrap();
    let b = tl.insert_clip(0, screen(1, 4.0, 4.0, 10.0, 20.0)).unwrap();
    tl.set_transition(a, Edge::End, fade(1.0)).unwrap();
    assert_eq!(tl.tracks[0].transition_between(0), fade(1.0));
    let stills = tl.freeze_frame(s(4.0), s(1.0)).unwrap();
    // As when holding B's first frame: the cross fade now leads into the still.
    let still = tl.clip(stills[0]).unwrap();
    assert_eq!(still.transitions.start, fade(1.0));
    assert_eq!(still.transitions.end, None);
    assert_eq!(tl.clip(a).unwrap().transitions.end, fade(1.0));
    assert_eq!(tl.clip(b).unwrap().transitions.start, None);
    assert_eq!(tl.tracks[0].transition_between(0), fade(1.0));
    assert_eq!(tl.tracks[0].transition_between(1), None);
    check(&tl);
}

/// A screen recording at 1..5 s with a microphone of its file on track 1 and, when
/// `edge` is given, a color on track 2 whose edge lies there.
fn frozen_near_an_edge(edge: Option<Time>) -> (Timeline, ClipId, ClipId) {
    let mut tl = Timeline::with_tracks(3);
    let mut clip = screen(1, 1.0, 4.0, 0.0, 20.0);
    clip.transitions.start = fade(0.5);
    clip.transitions.end = fade(0.75);
    clip.audio.fade_in = s(0.25);
    clip.audio.fade_out = s(0.5);
    let id = tl.insert_clip(0, clip).unwrap();
    let mut sound = microphone(1, 1.0, 4.0, 0.0, 20.0);
    sound.audio.fade_in = s(0.25);
    sound.audio.fade_out = s(0.5);
    let sound = tl.insert_clip(1, sound).unwrap();
    if let Some(edge) = edge {
        // From the edge to 3 s, or from 3 s to the edge.
        let (from, to) = (edge.min(s(3.0)), edge.max(s(3.0)));
        let mut colored = color(0.0, 1.0);
        (colored.start, colored.duration) = (from, to - from);
        tl.insert_clip(2, colored).unwrap();
    }
    (tl, id, sound)
}

#[test]
fn freezing_a_tick_inside_an_edge_freezes_at_that_edge() {
    // A tick after the start: the time goes in at the start, so no sliver of the clip
    // is lost and no gap shows what lies below at its first frame.
    let (mut tl, id, sound) = frozen_near_an_edge(None);
    let stills = tl.freeze_frame(s(1.0) + Time(1), s(1.0)).unwrap();
    let still = tl.clip(stills[0]).unwrap();
    assert_eq!((still.start, still.end()), (s(1.0), s(2.0)));
    assert_eq!(still.source_in, Time(1), "the frame at the playhead");
    assert_eq!(still.transitions.start, fade(0.5));
    let rest = tl.clip(id).unwrap();
    assert_eq!(
        (rest.start, rest.end(), rest.source_in),
        (s(2.0), s(6.0), Time::ZERO)
    );
    assert_eq!(rest.transitions.start, None, "the still leads in");
    assert_eq!(rest.audio.fade_in, s(0.25));
    let sound = tl.clip(sound).unwrap();
    assert_eq!((sound.start, sound.audio.fade_in), (s(2.0), s(0.25)));
    check(&tl);

    // A tick before the end: the time goes in at the end, after the whole clip, and
    // the still holds the frame at the playhead.
    let (mut tl, id, sound) = frozen_near_an_edge(None);
    let stills = tl.freeze_frame(s(5.0) - Time(1), s(1.0)).unwrap();
    let still = tl.clip(stills[0]).unwrap();
    assert_eq!((still.start, still.end()), (s(5.0), s(6.0)));
    assert_eq!(still.source_in, s(4.0) - Time(1));
    assert_eq!(still.transitions.end, fade(0.75));
    let rest = tl.clip(id).unwrap();
    assert_eq!((rest.start, rest.end()), (s(1.0), s(5.0)));
    assert_eq!(rest.transitions.end, None, "the still fades out");
    assert_eq!(rest.audio.fade_out, s(0.5));
    let sound = tl.clip(sound).unwrap();
    assert_eq!((sound.end(), sound.audio.fade_out), (s(5.0), s(0.5)));
    check(&tl);

    // On a magnetic track, too: the recording keeps its first half millisecond.
    let half = Time::from_millis(1) / 2;
    let mut tl = Timeline::with_tracks(1);
    tl.insert_clip(0, color(0.0, 2.0)).unwrap();
    let rec = tl.insert_clip(0, screen(1, 2.0, 4.0, 0.0, 20.0)).unwrap();
    tl.set_magnetic(0, true).unwrap();
    let stills = tl.freeze_frame(s(2.0) + half, s(1.0)).unwrap();
    assert_eq!(ids(&tl, 0)[1..], [stills[0], rec]);
    assert_eq!(layout(&tl, 0), [(0.0, 2.0), (2.0, 3.0), (3.0, 7.0)]);
    assert_eq!(tl.clip(rec).unwrap().source_in, Time::ZERO);
    check(&tl);
    // A magnetic track next to a webcam on a normal one: both stills start together.
    let mut tl = Timeline::with_tracks(2);
    tl.insert_clip(0, screen(1, 0.0, 4.0, 0.0, 20.0)).unwrap();
    tl.insert_clip(0, screen(1, 4.0, 4.0, 10.0, 20.0)).unwrap();
    tl.set_magnetic(0, true).unwrap();
    let webcam = tl.insert_clip(1, camera(2, 0.0, 8.0, 0.0, 20.0)).unwrap();
    let stills = tl.freeze_frame(Time(100), s(1.0)).unwrap();
    for (track, still) in stills.iter().enumerate() {
        assert_eq!(ids(&tl, track)[0], *still);
        let still = tl.clip(*still).unwrap();
        assert_eq!((still.start, still.end()), (Time::ZERO, s(1.0)));
    }
    let webcam = tl.clip(webcam).unwrap();
    assert_eq!((webcam.start, webcam.end()), (s(1.0), s(9.0)));
    assert_eq!(layout(&tl, 0)[1..], [(1.0, 5.0), (5.0, 9.0)]);
    check(&tl);
}

#[test]
fn freezing_a_tick_inside_a_cross_dissolve_keeps_it() {
    let pair = || {
        let mut tl = Timeline::with_tracks(1);
        let a = tl.insert_clip(0, screen(1, 0.0, 1.0, 0.0, 20.0)).unwrap();
        let b = tl.insert_clip(0, screen(1, 1.0, 4.0, 10.0, 20.0)).unwrap();
        tl.set_transition(a, Edge::End, fade(0.5)).unwrap();
        assert_eq!(tl.tracks[0].transition_between(0), fade(0.5));
        (tl, a, b)
    };
    // Into B a tick after the cut: the dissolve now leads into the still of B.
    let (mut tl, a, b) = pair();
    let stills = tl.freeze_frame(s(1.0) + Time(1), s(1.0)).unwrap();
    assert_eq!(ids(&tl, 0), [a, stills[0], b]);
    assert_eq!(layout(&tl, 0), [(0.0, 1.0), (1.0, 2.0), (2.0, 6.0)]);
    assert_eq!(tl.tracks[0].transition_between(0), fade(0.5));
    assert_eq!(tl.tracks[0].transition_between(1), None);
    check(&tl);
    // Out of A a tick before the cut: the dissolve now leads out of the still of A.
    let (mut tl, a, b) = pair();
    let stills = tl.freeze_frame(s(1.0) - Time(1), s(1.0)).unwrap();
    assert_eq!(ids(&tl, 0), [a, stills[0], b]);
    assert_eq!(layout(&tl, 0), [(0.0, 1.0), (1.0, 2.0), (2.0, 6.0)]);
    assert_eq!(tl.tracks[0].transition_between(0), None);
    assert_eq!(tl.tracks[0].transition_between(1), fade(0.5));
    check(&tl);
}

#[test]
fn freezing_a_tick_inside_an_edge_next_to_another_drops_the_sliver_but_keeps_its_looks() {
    // Another clip's edge lies between the playhead and the clip's start: the time goes
    // in at the playhead, the head too short to stay goes, and the still takes over the
    // transition as if frozen right at the start; the rest keeps its audio fade.
    let (mut tl, id, sound) = frozen_near_an_edge(Some(s(1.0) + Time(1)));
    let at = s(1.0) + Time(2);
    let stills = tl.freeze_frame(at, s(1.0)).unwrap();
    let still = tl.clip(stills[0]).unwrap();
    assert_eq!(still.start, at);
    assert_eq!(still.transitions.start, fade(0.5));
    let rest = tl.clip(id).unwrap();
    assert_eq!(rest.start, still.end());
    assert_eq!(rest.transitions.start, None, "the still leads in");
    assert_eq!(rest.audio.fade_in, s(0.25));
    assert_eq!(tl.clip(sound).unwrap().audio.fade_in, s(0.25));
    check(&tl);

    // The same at the end: the tail goes, and the still holds the last frame.
    let (mut tl, id, sound) = frozen_near_an_edge(Some(s(5.0) - Time(1)));
    let at = s(5.0) - Time(2);
    let stills = tl.freeze_frame(at, s(1.0)).unwrap();
    let still = tl.clip(stills[0]).unwrap();
    assert_eq!(still.start, at);
    assert_eq!(still.transitions.end, fade(0.75));
    let rest = tl.clip(id).unwrap();
    assert_eq!(rest.end(), still.start);
    assert_eq!(rest.transitions.end, None, "the still fades out");
    assert_eq!(rest.audio.fade_out, s(0.5));
    assert_eq!(tl.clip(sound).unwrap().audio.fade_out, s(0.5));
    check(&tl);
}

#[test]
fn freezing_leaves_audio_on_magnetic_tracks_playing() {
    let mut tl = recording_edit();
    tl.set_magnetic(1, true).unwrap();
    tl.freeze_frame(s(4.0), s(2.0)).unwrap();
    assert_eq!(layout(&tl, 1), [(0.0, 10.0)]);
    assert_eq!(layout(&tl, 0), [(0.0, 4.0), (4.0, 6.0), (6.0, 12.0)]);
    check(&tl);
}

#[test]
fn freezing_skips_locked_tracks() {
    let mut tl = recording_edit();
    tl.tracks[2].locked = true;
    tl.tracks[5].locked = true;
    let stills = tl.freeze_frame(s(4.0), s(2.0)).unwrap();
    assert_eq!(stills.len(), 1);
    assert_eq!(layout(&tl, 2), [(0.0, 10.0)]);
    assert_eq!(layout(&tl, 5), [(7.0, 8.0)]);
    check(&tl);
}

#[test]
fn frames_are_held_of_playing_video() {
    let still = at_speed(camera(1, 0.0, 1.0, 0.0, 10.0), Speed::STILL);
    for (clip, can_be_still, can_hold) in [
        (screen(1, 0.0, 1.0, 0.0, 10.0), true, true),
        (camera(1, 0.0, 1.0, 0.0, 10.0), true, true),
        (still, true, false),
        (microphone(1, 0.0, 1.0, 0.0, 10.0), false, false),
        (picture(0.0, 1.0), false, false),
        (color(0.0, 1.0), false, false),
        (callout(0.0, 1.0), false, false),
    ] {
        assert_eq!(
            (clip.can_be_still(), clip.can_hold_frame()),
            (can_be_still, can_hold),
            "{:?}",
            clip.source
        );
    }
}

#[test]
fn freezing_needs_a_picture() {
    let mut tl = Timeline::with_tracks(2);
    tl.insert_clip(0, microphone(1, 0.0, 10.0, 0.0, 20.0))
        .unwrap();
    tl.insert_clip(1, callout(0.0, 10.0)).unwrap();
    tl.insert_clip(1, picture(10.0, 5.0)).unwrap();
    let before = tl.clone();
    assert_eq!(tl.freeze_frame(s(4.0), s(1.0)), Err(EditError::Nothing));
    assert_eq!(tl.freeze_frame(s(12.0), s(1.0)), Err(EditError::Nothing));
    assert_eq!(tl.freeze_frame(s(40.0), s(1.0)), Err(EditError::Nothing));
    assert_eq!(tl, before);
}

// ---------------------------------------------------------------- hold, still length

#[test]
fn holding_the_last_frame_inserts_time_on_all_tracks() {
    let mut tl = Timeline::with_tracks(4);
    let rec = tl.insert_clip(0, screen(1, 0.0, 4.0, 0.0, 10.0)).unwrap();
    let next = tl.insert_clip(0, screen(1, 4.0, 4.0, 6.0, 10.0)).unwrap();
    tl.insert_clip(1, microphone(1, 0.0, 4.0, 0.0, 10.0))
        .unwrap();
    tl.insert_clip(1, microphone(1, 4.0, 4.0, 6.0, 10.0))
        .unwrap();
    tl.insert_clip(2, microphone(3, 0.0, 10.0, 0.0, 60.0))
        .unwrap();
    tl.insert_clip(3, callout(3.0, 2.0)).unwrap();
    tl.add_marker(s(5.0), "");
    tl.set_transition(rec, Edge::End, fade(1.0)).unwrap();
    let still = tl.hold_frame(rec, Edge::End, s(2.0), FPS30).unwrap();
    assert_eq!(layout(&tl, 0), [(0.0, 4.0), (4.0, 6.0), (6.0, 10.0)]);
    assert_eq!(
        layout(&tl, 1),
        [(0.0, 4.0), (6.0, 10.0)],
        "the microphone pauses"
    );
    assert_eq!(layout(&tl, 2), [(0.0, 10.0)], "music keeps playing");
    assert_eq!(layout(&tl, 3), [(3.0, 7.0)]);
    assert_eq!(tl.markers[0].time, s(7.0));
    let held = tl.clip(still).unwrap();
    assert!(held.is_still());
    assert_eq!(held.source_in, s(4.0) - frame());
    // The cross fade now leaves the held frame.
    assert_eq!(held.transitions.end, fade(1.0));
    assert_eq!(tl.clip(rec).unwrap().transitions.end, None);
    assert_eq!(tl.clip(next).unwrap().transitions.start, fade(1.0));
    assert_eq!(tl.tracks[0].transition_between(1), fade(1.0));
    check(&tl);
}

#[test]
fn holding_the_first_frame() {
    let mut tl = Timeline::with_tracks(2);
    tl.insert_clip(0, color(0.0, 2.0)).unwrap();
    let rec = tl.insert_clip(0, screen(1, 3.0, 4.0, 1.5, 10.0)).unwrap();
    tl.insert_clip(1, microphone(1, 3.0, 4.0, 1.5, 10.0))
        .unwrap();
    tl.set_transition(rec, Edge::Start, fade(0.5)).unwrap();
    let still = tl.hold_frame(rec, Edge::Start, s(1.0), FPS30).unwrap();
    assert_eq!(layout(&tl, 0), [(0.0, 2.0), (3.0, 4.0), (4.0, 8.0)]);
    assert_eq!(layout(&tl, 1), [(4.0, 8.0)]);
    let held = tl.clip(still).unwrap();
    assert_eq!(held.source_in, s(1.5));
    assert_eq!(held.transitions.start, fade(0.5));
    assert_eq!(tl.clip(rec).unwrap().transitions.start, None);
    // Only clips with a picture hold frames.
    let colored = tl.tracks[0].clips[0].id;
    assert_eq!(
        tl.hold_frame(colored, Edge::End, s(1.0), FPS30),
        Err(EditError::Nothing)
    );
    check(&tl);
}

#[test]
fn clips_held_together_wait_once() {
    // The screen, microphone and webcam of a recording (the webcam file as long as the
    // screen recording, a frame longer, or one that stopped half way), the next
    // recording after them, music and a callout over the recording.
    fn edit(extra: Time) -> (Timeline, Vec<ClipId>) {
        let mut tl = Timeline::with_tracks(5);
        let link = Some(tl.new_link_id());
        let linked = |clip: Clip| Clip { link, ..clip };
        let rec = tl
            .insert_clip(0, linked(screen(1, 0.0, 3.0, 0.0, 10.0)))
            .unwrap();
        let mic = tl
            .insert_clip(1, linked(microphone(1, 0.0, 3.0, 0.0, 10.0)))
            .unwrap();
        let mut webcam = linked(camera(2, 0.0, 3.0, 0.0, 10.0));
        webcam.duration += extra;
        let cam = tl.insert_clip(2, webcam).unwrap();
        tl.insert_clip(0, screen(1, 4.0, 2.0, 5.0, 10.0)).unwrap();
        tl.insert_clip(2, camera(2, 4.0, 2.0, 5.0, 10.0)).unwrap();
        tl.insert_clip(3, microphone(3, 0.0, 10.0, 0.0, 60.0))
            .unwrap();
        tl.insert_clip(3, callout(10.0, 1.0)).unwrap();
        tl.insert_clip(4, callout(2.0, 0.5)).unwrap();
        tl.add_marker(s(5.0), "");
        (tl, vec![rec, mic, cam])
    }
    let times = |tl: &Timeline, track: usize| -> Vec<(Time, Time, bool)> {
        tl.tracks[track]
            .clips
            .iter()
            .map(|c| (c.start, c.end(), c.is_still()))
            .collect()
    };
    let (zero, two, three) = (Time::ZERO, s(2.0), s(3.0));
    let next = [(s(6.0), s(8.0), false)];
    for extra in [Time::ZERO, frame(), -s(1.5)] {
        let cam_end = three + extra;
        // The time goes in where the recording ends, and the stills last until then.
        let over = three.max(cam_end) + two;
        let (mut tl, selected) = edit(extra);
        let stills = tl.hold_frames(&selected, Edge::End, two, FPS30).unwrap();
        assert_eq!(stills.len(), 2, "the microphone has no picture");
        assert_eq!(
            times(&tl, 0),
            [(zero, three, false), (three, over, true), next[0]],
            "{extra:?}"
        );
        assert_eq!(times(&tl, 1), [(zero, three, false)], "it pauses");
        assert_eq!(
            times(&tl, 2),
            [(zero, cam_end, false), (cam_end, over, true), next[0]],
            "{extra:?}"
        );
        assert_eq!(
            layout(&tl, 3),
            [(0.0, 10.0), (12.0, 13.0)],
            "music plays on"
        );
        assert_eq!(layout(&tl, 4), [(2.0, 2.5)], "over the recording: stays");
        assert_eq!(tl.markers[0].time, s(7.0));
        let webcam_still = tl.clip(stills[1]).unwrap();
        assert_eq!(webcam_still.source_in, cam_end - frame());
        check(&tl);

        let (mut tl, selected) = edit(extra);
        tl.hold_frames(&selected, Edge::Start, two, FPS30).unwrap();
        assert_eq!(
            times(&tl, 0),
            [(zero, two, true), (two, two + three, false), next[0]]
        );
        assert_eq!(times(&tl, 1), [(two, two + three, false)], "it waits");
        assert_eq!(
            times(&tl, 2),
            [(zero, two, true), (two, two + cam_end, false), next[0]],
            "{extra:?}"
        );
        assert_eq!(layout(&tl, 4), [(4.0, 4.5)]);
        assert_eq!(tl.markers[0].time, s(7.0));
        check(&tl);
    }
    // A webcam that stopped half way holds as far as its track is free.
    let (mut tl, selected) = edit(-s(1.5));
    tl.insert_clip(2, camera(4, 2.0, 0.5, 0.0, 10.0)).unwrap();
    tl.hold_frames(&selected, Edge::End, two, FPS30).unwrap();
    assert_eq!(
        layout(&tl, 2),
        [(0.0, 1.5), (1.5, 2.0), (2.0, 2.5), (6.0, 8.0)]
    );
    assert_eq!(layout(&tl, 0), [(0.0, 3.0), (3.0, 5.0), (6.0, 8.0)]);
    check(&tl);
    // Holds at different times insert their own time each, from the right: as if
    // holding the later one first.
    let mut tl = Timeline::with_tracks(2);
    let first = tl.insert_clip(0, screen(1, 0.0, 3.0, 0.0, 10.0)).unwrap();
    let second = tl.insert_clip(1, camera(2, 1.0, 3.0, 0.0, 10.0)).unwrap();
    let mut one_by_one = tl.clone();
    one_by_one
        .hold_frame(second, Edge::End, two, FPS30)
        .unwrap();
    one_by_one.hold_frame(first, Edge::End, two, FPS30).unwrap();
    tl.hold_frames(&[first, second], Edge::End, two, FPS30)
        .unwrap();
    assert_eq!(layout(&tl, 0), [(0.0, 3.0), (3.0, 5.0)]);
    assert_eq!(layout(&tl, 1), [(1.0, 4.0), (6.0, 8.0)]);
    assert_eq!(layout(&tl, 1), layout(&one_by_one, 1));
    assert_eq!(layout(&tl, 0), layout(&one_by_one, 0));
    check(&tl);
}

#[test]
fn still_lengths_change_with_their_linked_stills() {
    let mut tl = recording_edit();
    let stills = tl.freeze_frame(s(4.0), s(2.0)).unwrap();
    tl.set_still_length(stills[0], s(3.0)).unwrap();
    for id in &stills {
        assert_eq!(tl.clip(*id).unwrap().duration, s(3.0));
    }
    assert_eq!(layout(&tl, 0), [(0.0, 4.0), (4.0, 7.0), (7.0, 13.0)]);
    assert_eq!(layout(&tl, 1), [(0.0, 4.0), (7.0, 13.0)]);
    assert_eq!(layout(&tl, 4), [(2.0, 9.0)]);
    assert_eq!(tl.markers[0].time, s(11.0));
    tl.set_still_length(stills[1], s(1.0)).unwrap();
    assert_eq!(layout(&tl, 0), [(0.0, 4.0), (4.0, 5.0), (5.0, 11.0)]);
    assert_eq!(layout(&tl, 2), [(0.0, 4.0), (4.0, 5.0), (5.0, 11.0)]);
    assert_eq!(layout(&tl, 5), [(8.0, 9.0)]);
    assert_eq!(tl.markers[0].time, s(9.0));
    check(&tl);
    let rec = tl.tracks[0].clips[0].id;
    assert_eq!(tl.set_still_length(rec, s(1.0)), Err(EditError::Nothing));
}

#[test]
fn a_blocked_still_shrink_changes_nothing() {
    let mut tl = recording_edit();
    let stills = tl.freeze_frame(s(4.0), s(2.0)).unwrap();
    // Narration crossing the still's end stays, the clip after it would move into it.
    let narration = tl.tracks.len();
    tl.add_track(narration);
    tl.insert_clip(narration, microphone(9, 5.0, 2.0, 0.0, 60.0))
        .unwrap();
    tl.insert_clip(narration, microphone(9, 7.0, 1.0, 5.0, 60.0))
        .unwrap();
    let before = tl.clone();
    assert_eq!(
        tl.set_still_length(stills[0], s(0.5)),
        Err(EditError::Overlap)
    );
    assert_eq!(tl, before);
    // Narration inside the removed time stays, so a later clip cannot move past it.
    let mut tl = recording_edit();
    let stills = tl.freeze_frame(s(4.0), s(2.0)).unwrap();
    let narration = tl.tracks.len();
    tl.add_track(narration);
    tl.insert_clip(narration, microphone(9, 5.0, 0.5, 0.0, 60.0))
        .unwrap();
    tl.insert_clip(narration, microphone(9, 6.0, 0.4, 5.0, 60.0))
        .unwrap();
    let before = tl.clone();
    assert_eq!(
        tl.set_still_length(stills[0], s(0.5)),
        Err(EditError::Overlap)
    );
    assert_eq!(tl, before);
}

#[test]
fn shrinking_a_still_cuts_static_clips_over_its_end() {
    // A callout on the freeze frame that runs past its end loses the removed time.
    let mut tl = Timeline::with_tracks(2);
    tl.insert_clip(0, screen(1, 0.0, 6.0, 0.0, 20.0)).unwrap();
    let stills = tl.freeze_frame(s(2.0), s(3.0)).unwrap();
    let mut note = callout(4.0, 1.5);
    note.transform.opacity.set_at(s(1.2), 0.5, true);
    let note = tl.insert_clip(1, note).unwrap();
    tl.set_still_length(stills[0], s(1.0)).unwrap();
    assert_eq!(layout(&tl, 0), [(0.0, 2.0), (2.0, 3.0), (3.0, 7.0)]);
    assert_eq!(layout(&tl, 1), [(3.0, 3.5)]);
    let keyframe = &tl.clip(note).unwrap().transform.opacity.keyframes[0];
    assert_eq!(keyframe.time, s(0.2), "the keyframe stays on its moment");
    check(&tl);
}

#[test]
fn shrinking_a_still_removes_static_clips_from_the_removed_time() {
    let mut tl = Timeline::with_tracks(4);
    tl.insert_clip(0, screen(1, 0.0, 10.0, 0.0, 20.0)).unwrap();
    let still = tl.freeze_frame(s(5.0), s(3.0)).unwrap()[0];
    // A callout snapped to the freeze with another one right after it, one inside
    // the time that goes and one that ends in it.
    tl.insert_clip(1, callout(5.0, 3.0)).unwrap();
    tl.insert_clip(1, callout(8.0, 2.0)).unwrap();
    let inside = tl.insert_clip(2, callout(7.2, 0.5)).unwrap();
    tl.insert_clip(3, callout(4.0, 3.5)).unwrap();
    tl.set_still_length(still, s(2.0)).unwrap();
    assert_eq!(layout(&tl, 0), [(0.0, 5.0), (5.0, 7.0), (7.0, 12.0)]);
    assert_eq!(
        layout(&tl, 1),
        [(5.0, 7.0), (7.0, 9.0)],
        "nothing covers the video that plays on"
    );
    assert!(tl.clip(inside).is_none());
    assert_eq!(layout(&tl, 3), [(4.0, 7.0)]);
    check(&tl);
}

#[test]
fn inserted_time_moves_the_keyframes_of_stretched_static_clips() {
    // A callout over a recording fades out from 8 s to 9 s, when what it points at
    // goes away. Time inserted before that stretches the callout, and the fade-out
    // goes with the recording, on normal and magnetic tracks.
    let edit = |magnetic: bool| {
        let mut tl = Timeline::with_tracks(2);
        tl.insert_clip(0, screen(1, 0.0, 10.0, 0.0, 60.0)).unwrap();
        let mut note = callout(0.0, 10.0);
        note.transform.opacity.set_at(s(3.0), 1.0, true);
        note.transform.opacity.set_at(s(8.0), 1.0, true);
        note.transform.opacity.set_at(s(9.0), 0.0, true);
        let note = tl.insert_clip(1, note).unwrap();
        tl.set_magnetic(1, magnetic).unwrap();
        (tl, note)
    };
    let times = |tl: &Timeline, id: ClipId| -> Vec<f64> {
        let keys = &tl.clip(id).unwrap().transform.opacity.keyframes;
        keys.iter().map(|k| k.time.as_seconds()).collect()
    };
    for magnetic in [false, true] {
        let (mut tl, note) = edit(magnetic);
        let fading = tl.clip(note).unwrap().transform.opacity.at(s(8.5));
        tl.freeze_frame(s(5.0), s(2.0)).unwrap();
        assert_eq!(layout(&tl, 1), [(0.0, 12.0)], "{magnetic}");
        assert_eq!(times(&tl, note), [3.0, 10.0, 11.0], "{magnetic}");
        let clip = tl.clip(note).unwrap();
        assert_eq!(clip.transform.opacity.at(s(10.5)), fading);
        // Holding the last frame of the first half of the recording.
        let (mut tl, note) = edit(magnetic);
        let first = tl.tracks[0].clips[0].id;
        tl.split(&[first], s(5.0)).unwrap();
        tl.hold_frame(first, Edge::End, s(2.0), FPS30).unwrap();
        assert_eq!(times(&tl, note), [3.0, 10.0, 11.0], "{magnetic}");
        // And growing that still by another second.
        let still = tl.tracks[0].clips[1].id;
        tl.set_still_length(still, s(3.0)).unwrap();
        assert_eq!(times(&tl, note), [3.0, 11.0, 12.0], "{magnetic}");
        check(&tl);
    }
}

#[test]
fn removed_time_moves_the_keyframes_of_shrunk_static_clips() {
    let mut tl = Timeline::with_tracks(2);
    tl.insert_clip(0, screen(1, 0.0, 6.0, 0.0, 20.0)).unwrap();
    let still = tl.freeze_frame(s(2.0), s(3.0)).unwrap()[0];
    // A callout from before the freeze to after it, its keyframe over the video at
    // 6.2 s (media 3.2 s).
    let mut note = callout(1.0, 5.5);
    note.transform.opacity.set_at(s(0.5), 0.0, true);
    note.transform.opacity.set_at(s(5.2), 0.5, true);
    let note = tl.insert_clip(1, note).unwrap();
    let media_under = |tl: &Timeline, index: usize| {
        let c = tl.clip(note).unwrap();
        let t = c.start + c.transform.opacity.keyframes[index].time;
        tl.tracks[0].clip_at(t).unwrap().source_time(t)
    };
    let before = media_under(&tl, 1);
    tl.set_still_length(still, s(1.0)).unwrap();
    assert_eq!(layout(&tl, 1), [(1.0, 4.5)]);
    let keys = &tl.clip(note).unwrap().transform.opacity.keyframes;
    let times: Vec<f64> = keys.iter().map(|k| k.time.as_seconds()).collect();
    assert_eq!(times, [0.5, 3.2]);
    assert_eq!(media_under(&tl, 1), before, "over the same moment");
    // Keyframes in the removed time (2 s to 4 s of the callout) go. The curve is cut
    // there: it keeps its value until 2 s and goes on with the one it had at 4 s.
    let mut tl = Timeline::with_tracks(2);
    tl.insert_clip(0, screen(1, 0.0, 6.0, 0.0, 20.0)).unwrap();
    let still = tl.freeze_frame(s(2.0), s(3.0)).unwrap()[0];
    let mut note = callout(1.0, 5.5);
    for (t, value) in [(0.5, 0.0), (2.5, 0.2), (3.0, 0.8), (5.2, 0.5)] {
        note.transform.opacity.set_at(s(t), value, true);
    }
    let note = tl.insert_clip(1, note).unwrap();
    let old = tl.clip(note).unwrap().transform.opacity.clone();
    tl.set_still_length(still, s(1.0)).unwrap();
    let keys = &tl.clip(note).unwrap().transform.opacity.keyframes;
    let (first, last) = (keys[0], keys[keys.len() - 1]);
    assert_eq!((first.time, first.value), (s(0.5), 0.0));
    assert_eq!((last.time, last.value), (s(3.2), 0.5));
    // A millisecond before the cut the value is held; the eased segments it cuts get
    // keyframes of their own, so the curve stays on both sides.
    let held = s(2.0) - Time::from_millis(1);
    let hold = keys.iter().position(|k| k.easing == Easing::Hold).unwrap();
    assert_eq!((keys[hold].time, keys[hold].value), (held, old.at(held)));
    let cut = keys[hold + 1];
    assert_eq!((cut.time, cut.value), (s(2.0), old.at(s(4.0))));
    for t in [0.5, 1.0, 1.5, 1.75, 1.9, 2.0, 2.05, 2.5, 3.0, 3.5] {
        let was = if t < 2.0 {
            old.at(s(t))
        } else {
            old.at(s(t + 2.0))
        };
        let now = tl.clip(note).unwrap().transform.opacity.at(s(t));
        assert!((now - was).abs() <= 0.6 * SPLIT_TOLERANCE as f32, "{t}");
    }
    check(&tl);
}

#[test]
fn shrinking_a_still_keeps_the_animation_over_what_plays_on() {
    // A callout fades out from inside a freeze into the video after it.
    let mut tl = Timeline::with_tracks(2);
    tl.insert_clip(0, screen(1, 0.0, 10.0, 0.0, 20.0)).unwrap();
    let still = tl.freeze_frame(s(5.0), s(3.0)).unwrap()[0];
    let mut note = callout(4.0, 6.0);
    note.transform.opacity.set_at(s(0.5), 0.4, true);
    note.transform.opacity.set_at(s(2.0), 1.0, true);
    note.transform.opacity.set_at(s(5.0), 0.0, true);
    let note = tl.insert_clip(1, note).unwrap();
    // The opacity over a moment of the video before the freeze (0), of the still (1)
    // or of the video after it (2), `offset` seconds into it.
    let opacity = |tl: &Timeline, part: usize, offset: f64| {
        let shown = clip_on(tl, 0, part);
        let t = shown.start + s(offset);
        let c = tl.clip(note).unwrap();
        c.transform.opacity.at(t - c.start)
    };
    let moments = [
        (0, 4.5),
        (0, 4.9),
        (1, 0.0),
        (1, 0.5),
        (1, 0.99),
        (2, 0.0),
        (2, 0.25),
        (2, 0.5),
        (2, 0.75),
        (2, 1.0),
        (2, 1.5),
    ];
    let sample = |tl: &Timeline| -> Vec<f32> {
        moments
            .iter()
            .map(|(part, offset)| opacity(tl, *part, *offset))
            .collect()
    };
    let before = sample(&tl);
    tl.set_still_length(still, s(1.0)).unwrap();
    assert_eq!(layout(&tl, 0), [(0.0, 5.0), (5.0, 6.0), (6.0, 11.0)]);
    let after = sample(&tl);
    // Within what the curve moves in the millisecond it holds before the cut.
    for ((moment, b), a) in moments.iter().zip(&before).zip(&after) {
        assert!((b - a).abs() < 1e-3, "{moment:?}: {before:?} {after:?}");
    }
    check(&tl);
}

#[test]
fn shrinking_a_still_keeps_eased_animations_before_and_after_the_removed_time() {
    // A callout fades in towards a keyframe inside the freeze and out after it, with
    // every easing: the removed time (6 s to 8 s) cuts both segments in their middle.
    for easing in Easing::ALL {
        let mut tl = Timeline::with_tracks(2);
        tl.insert_clip(0, screen(1, 0.0, 10.0, 0.0, 20.0)).unwrap();
        let still = tl.freeze_frame(s(5.0), s(3.0)).unwrap()[0];
        let mut note = callout(4.0, 6.0);
        note.transform.opacity.set_at(s(0.0), 0.0, true);
        note.transform.opacity.set_at(s(2.5), 1.0, true);
        note.transform.opacity.set_at(s(5.0), 0.0, true);
        note.transform.opacity.keyframes[0].easing = easing;
        note.transform.opacity.keyframes[1].easing = easing;
        let note = tl.insert_clip(1, note).unwrap();
        let opacity = |tl: &Timeline, t: f64| {
            let c = tl.clip(note).unwrap();
            c.transform.opacity.at(s(t) - c.start)
        };
        // Over the video before the freeze and the start of the still, then over the
        // video after it (2 s earlier once the still is shorter).
        let kept = [4.25, 4.5, 4.75, 5.0, 5.25, 5.5, 5.75, 5.95];
        let resumed = [8.0, 8.25, 8.5, 8.75, 9.0, 9.5, 9.9];
        let before: Vec<f32> = kept
            .iter()
            .chain(&resumed)
            .map(|t| opacity(&tl, *t))
            .collect();
        tl.set_still_length(still, s(1.0)).unwrap();
        let after: Vec<f32> = kept
            .iter()
            .map(|t| opacity(&tl, *t))
            .chain(resumed.iter().map(|t| opacity(&tl, t - 2.0)))
            .collect();
        // Both segments change by 1.
        let tolerance = SPLIT_TOLERANCE as f32 + 1e-4;
        for (b, a) in before.iter().zip(&after) {
            assert!(
                (b - a).abs() <= tolerance,
                "{easing:?}: {before:?} {after:?}"
            );
        }
        check(&tl);
    }
}

#[test]
fn a_cut_animation_keeps_its_hold_under_speed_of_range() {
    // Shrinking the freeze cuts the callout's fade; Speed of Range then rounds the
    // keyframe times. The keyframe that holds the value before the cut stays.
    let mut tl = Timeline::with_tracks(2);
    tl.insert_clip(0, screen(1, 0.0, 20.0, 0.0, 60.0)).unwrap();
    let still = tl.freeze_frame(s(5.0), s(3.0)).unwrap()[0];
    let mut note = callout(4.0, 8.0);
    note.transform.opacity.set_at(s(0.5), 0.0, true);
    note.transform.opacity.set_at(s(2.5), 1.0, true);
    note.transform.opacity.set_at(s(5.0), 0.0, true);
    for k in &mut note.transform.opacity.keyframes {
        k.easing = Easing::Linear;
    }
    let note = tl.insert_clip(1, note).unwrap();
    tl.set_still_length(still, s(1.0)).unwrap();
    let relative = [0.75, 1.0, 1.5, 1.9, 1.99];
    let opacity = &tl.clip(note).unwrap().transform.opacity;
    let before: Vec<f32> = relative.iter().map(|t| opacity.at(s(*t))).collect();
    for factor in [2.0, 3.0, 10.0] {
        let mut sped = tl.clone();
        sped.speed_range(s(4.0), s(8.0), x(factor), None, None)
            .unwrap();
        let opacity = &sped.clip(note).unwrap().transform.opacity;
        assert!(
            opacity.keyframes.iter().any(|k| k.easing == Easing::Hold),
            "{factor}: {:?}",
            opacity.keyframes
        );
        let after: Vec<f32> = relative
            .iter()
            .map(|t| opacity.at(s(*t / factor)))
            .collect();
        for (b, a) in before.iter().zip(&after) {
            assert!((b - a).abs() < 1e-3, "{factor}: {before:?} {after:?}");
        }
        check(&sped);
    }
}

#[test]
fn still_lengths_on_magnetic_tracks_keep_the_clip_order() {
    // A held last frame followed by short clips and a title card, all packed.
    let mut tl = Timeline::with_tracks(1);
    let rec = tl.insert_clip(0, screen(1, 0.0, 4.0, 0.0, 10.0)).unwrap();
    for start in [4.0, 5.0, 6.0, 7.0] {
        tl.insert_clip(0, color(start, 1.0)).unwrap();
    }
    tl.insert_clip(0, callout(8.0, 10.0)).unwrap();
    tl.set_magnetic(0, true).unwrap();
    let still = tl.hold_frame(rec, Edge::End, s(3.0), FPS30).unwrap();
    let order = ids(&tl, 0);
    assert_eq!(order[..2], [rec, still]);
    let held = layout(&tl, 0);
    tl.set_still_length(still, s(1.0)).unwrap();
    assert_eq!(ids(&tl, 0), order);
    assert_eq!(
        layout(&tl, 0),
        [
            (0.0, 4.0),
            (4.0, 5.0),
            (5.0, 6.0),
            (6.0, 7.0),
            (7.0, 8.0),
            (8.0, 9.0),
            (9.0, 19.0)
        ]
    );
    // Growing and shrinking again restores the held layout.
    tl.set_still_length(still, s(5.0)).unwrap();
    tl.set_still_length(still, s(3.0)).unwrap();
    assert_eq!(ids(&tl, 0), order);
    assert_eq!(layout(&tl, 0), held);
    check(&tl);
}

#[test]
fn still_lengths_leave_unrelated_magnetic_clips_alone() {
    let mut tl = Timeline::with_tracks(4);
    tl.insert_clip(0, screen(1, 0.0, 10.0, 0.0, 20.0)).unwrap();
    // Music in pieces, packed: it keeps playing through the freeze.
    tl.insert_clip(1, microphone(3, 0.0, 4.5, 0.0, 60.0))
        .unwrap();
    tl.insert_clip(1, microphone(3, 4.5, 0.5, 10.0, 60.0))
        .unwrap();
    tl.insert_clip(1, microphone(3, 5.0, 10.0, 20.0, 60.0))
        .unwrap();
    // Music, then a title card that starts after the freeze point.
    tl.insert_clip(2, microphone(4, 0.0, 4.0, 0.0, 60.0))
        .unwrap();
    tl.insert_clip(2, callout(4.0, 5.0)).unwrap();
    // Callouts, the middle one over the freeze point.
    tl.insert_clip(3, callout(0.0, 2.0)).unwrap();
    tl.insert_clip(3, callout(2.0, 4.0)).unwrap();
    tl.insert_clip(3, callout(6.0, 4.0)).unwrap();
    for track in 1..4 {
        tl.set_magnetic(track, true).unwrap();
    }
    let music = (layout(&tl, 1), ids(&tl, 1));
    let titled = layout(&tl, 2);
    let stills = tl.freeze_frame(s(3.0), s(2.0)).unwrap();
    assert_eq!((layout(&tl, 1), ids(&tl, 1)), music);
    assert_eq!(layout(&tl, 2), titled);
    assert_eq!(layout(&tl, 3), [(0.0, 2.0), (2.0, 8.0), (8.0, 12.0)]);
    for (length, middle) in [(0.5, 6.5), (3.0, 9.0), (2.0, 8.0)] {
        tl.set_still_length(stills[0], s(length)).unwrap();
        assert_eq!((layout(&tl, 1), ids(&tl, 1)), music, "{length}");
        assert_eq!(layout(&tl, 2), titled, "{length}");
        assert_eq!(
            layout(&tl, 3),
            [(0.0, 2.0), (2.0, middle), (middle, middle + 4.0)],
            "{length}"
        );
    }
    check(&tl);
}

#[test]
fn time_inserted_at_a_cut_of_a_magnetic_track_lengthens_a_static_neighbour() {
    // Callouts packed on a magnetic track, cut where the recording is cut.
    fn edit() -> Timeline {
        let mut tl = Timeline::with_tracks(2);
        tl.insert_clip(0, screen(1, 0.0, 5.0, 0.0, 60.0)).unwrap();
        tl.insert_clip(0, screen(1, 5.0, 5.0, 20.0, 60.0)).unwrap();
        let mut first = callout(0.0, 5.0);
        first.transform.opacity.set_at(s(5.0), 0.0, true);
        tl.insert_clip(1, first).unwrap();
        let mut second = callout(5.0, 5.0);
        second.transform.opacity.set_at(s(1.0), 0.0, true);
        tl.insert_clip(1, second).unwrap();
        tl.set_magnetic(1, true).unwrap();
        tl
    }
    /// The same with music instead of the first callout.
    fn music_first() -> Timeline {
        let mut tl = edit();
        let id = tl.tracks[1].clips[0].id;
        tl.tracks[1].clips[0] = Clip {
            id,
            ..microphone(3, 0.0, 5.0, 0.0, 60.0)
        };
        tl
    }
    let times = |tl: &Timeline| -> Vec<f64> {
        tl.tracks[1]
            .clips
            .iter()
            .map(|c| c.transform.opacity.keyframes[0].time.as_seconds())
            .collect()
    };
    // Freeze Frame at the cut, Hold Last Frame of the first part and Hold First Frame
    // of the second: the callout before the cut lasts longer (its keyframes stay).
    let mut frozen = edit();
    frozen.freeze_frame(s(5.0), s(2.0)).unwrap();
    let mut held_last = edit();
    let first = held_last.tracks[0].clips[0].id;
    held_last
        .hold_frame(first, Edge::End, s(2.0), FPS30)
        .unwrap();
    let mut held_first = edit();
    let second = held_first.tracks[0].clips[1].id;
    held_first
        .hold_frame(second, Edge::Start, s(2.0), FPS30)
        .unwrap();
    for tl in [&frozen, &held_last, &held_first] {
        assert_eq!(layout(tl, 0), [(0.0, 5.0), (5.0, 7.0), (7.0, 12.0)]);
        assert_eq!(layout(tl, 1), [(0.0, 7.0), (7.0, 12.0)], "in sync");
        assert_eq!(times(tl), [5.0, 1.0]);
        check(tl);
    }
    // After music the callout's head lasts longer, and its keyframes move along.
    let mut tl = music_first();
    tl.freeze_frame(s(5.0), s(2.0)).unwrap();
    assert_eq!(layout(&tl, 1), [(0.0, 5.0), (5.0, 12.0)]);
    let keyframe = &clip_on(&tl, 1, 1).transform.opacity.keyframes[0];
    assert_eq!(keyframe.time, s(3.0));
    check(&tl);
    // Media on both sides keeps playing (audio on magnetic tracks cannot pause).
    let mut tl = edit();
    for (i, clip) in tl.tracks[1].clips.iter_mut().enumerate() {
        *clip = Clip {
            id: clip.id,
            ..microphone(3, 5.0 * i as f64, 5.0, 10.0 * i as f64, 60.0)
        };
    }
    let music = layout(&tl, 1);
    tl.freeze_frame(s(5.0), s(2.0)).unwrap();
    assert_eq!(layout(&tl, 1), music);
    // Changing the still's length afterwards gives what freezing that long gives.
    for make in [edit, music_first] {
        for length in [0.5, 3.0] {
            let mut changed = make();
            let still = changed.freeze_frame(s(5.0), s(2.0)).unwrap()[0];
            changed.set_still_length(still, s(length)).unwrap();
            let mut direct = make();
            direct.freeze_frame(s(5.0), s(length)).unwrap();
            assert!(changed == direct, "{length}");
        }
    }
}

#[test]
fn time_inserted_where_a_magnetic_track_ends_leaves_its_last_clip_alone() {
    // Captions that end where the time goes in: nothing after them has to keep in
    // sync, so they stay as they are on magnetic tracks, too.
    fn edit(magnetic: bool, video: f64) -> Timeline {
        let mut tl = Timeline::with_tracks(2);
        tl.insert_clip(0, screen(1, 0.0, video, 0.0, 60.0)).unwrap();
        tl.insert_clip(1, callout(0.0, 2.0)).unwrap();
        tl.insert_clip(1, callout(2.0, 3.0)).unwrap();
        tl.set_magnetic(1, magnetic).unwrap();
        tl
    }
    for magnetic in [false, true] {
        let mut frozen = edit(magnetic, 10.0);
        frozen.freeze_frame(s(5.0), s(2.0)).unwrap();
        let mut held = edit(magnetic, 5.0);
        let rec = held.tracks[0].clips[0].id;
        held.hold_frame(rec, Edge::End, s(2.0), FPS30).unwrap();
        for tl in [&frozen, &held] {
            assert_eq!(layout(tl, 1), [(0.0, 2.0), (2.0, 5.0)], "{magnetic}");
            check(tl);
        }
        // Changing the still's length afterwards gives what freezing that long gives.
        for length in [0.5, 3.0] {
            let mut changed = edit(magnetic, 10.0);
            let still = changed.freeze_frame(s(5.0), s(2.0)).unwrap()[0];
            changed.set_still_length(still, s(length)).unwrap();
            let mut direct = edit(magnetic, 10.0);
            direct.freeze_frame(s(5.0), s(length)).unwrap();
            assert!(changed == direct, "{magnetic} {length}");
            assert_eq!(layout(&changed, 1), [(0.0, 2.0), (2.0, 5.0)]);
        }
    }
}

#[test]
fn shrinking_a_still_cuts_the_last_caption_of_a_magnetic_track() {
    // The last caption of its track ends with the freeze (snapped to it, or running
    // into it): nothing covers the video that plays on, on magnetic tracks too.
    for magnetic in [false, true] {
        for first in [5.0, 4.0] {
            let mut tl = Timeline::with_tracks(2);
            tl.insert_clip(0, screen(1, 0.0, 10.0, 0.0, 60.0)).unwrap();
            let still = tl.freeze_frame(s(5.0), s(3.0)).unwrap()[0];
            tl.insert_clip(1, callout(0.0, first)).unwrap();
            tl.insert_clip(1, callout(first, 8.0 - first)).unwrap();
            tl.set_magnetic(1, magnetic).unwrap();
            tl.set_still_length(still, s(1.0)).unwrap();
            assert_eq!(layout(&tl, 0), [(0.0, 5.0), (5.0, 6.0), (6.0, 11.0)]);
            assert_eq!(
                layout(&tl, 1),
                [(0.0, first), (first, 6.0)],
                "{magnetic} {first}"
            );
            check(&tl);
        }
    }
}

#[test]
fn still_lengths_keep_magnetic_tracks_in_sync_across_a_cut_inside_the_still() {
    // Captions cut inside the freeze (a caption edge dragged into it), or where it
    // ends: a magnetic track follows a change of its length like a normal one, so
    // every later caption edge stays over its moment of the recording.
    fn edit(magnetic: bool, cuts: &[f64]) -> (Timeline, ClipId) {
        let mut tl = Timeline::with_tracks(2);
        tl.insert_clip(0, screen(1, 0.0, 20.0, 0.0, 60.0)).unwrap();
        let still = tl.freeze_frame(s(5.0), s(3.0)).unwrap()[0];
        let mut start = 0.0;
        for end in cuts.iter().chain([&20.0]) {
            let mut caption = callout(start, end - start);
            if *end == 20.0 {
                // A keyframe over the recording at 16 s (media 13 s).
                caption.transform.opacity.set_at(s(16.0 - start), 0.5, true);
            }
            tl.insert_clip(1, caption).unwrap();
            start = *end;
        }
        tl.set_magnetic(1, magnetic).unwrap();
        (tl, still)
    }
    // The recording's moments under the edges and keyframes of the captions over the
    // video after the freeze.
    let moments = |tl: &Timeline| -> Vec<Time> {
        let resumed = clip_on(tl, 0, 2);
        let mut moments = Vec::new();
        for c in &tl.tracks[1].clips {
            let keys = c
                .transform
                .opacity
                .keyframes
                .iter()
                .map(|k| c.start + k.time);
            for t in [c.start, c.end() - Time::from_ticks(1)]
                .into_iter()
                .chain(keys)
            {
                if resumed.contains(t) {
                    moments.push(resumed.source_time(t));
                }
            }
        }
        moments
    };
    for (cuts, longer, shorter) in [
        (
            &[6.0][..],
            vec![(0.0, 6.0), (6.0, 22.0)],
            vec![(0.0, 6.0), (6.0, 18.0)],
        ),
        (
            &[6.0, 8.0][..],
            vec![(0.0, 6.0), (6.0, 10.0), (10.0, 22.0)],
            vec![(0.0, 6.0), (6.0, 18.0)],
        ),
    ] {
        for (length, captions) in [(5.0, &longer), (1.0, &shorter)] {
            let mut normal = edit(false, cuts);
            let mut packed = edit(true, cuts);
            let before = moments(&packed.0);
            normal.0.set_still_length(normal.1, s(length)).unwrap();
            packed.0.set_still_length(packed.1, s(length)).unwrap();
            assert_eq!(layout(&packed.0, 1), *captions, "{cuts:?} {length}");
            assert_eq!(moments(&packed.0), moments(&normal.0), "{cuts:?} {length}");
            // What lay after the freeze before lies after it now.
            let after = moments(&packed.0);
            assert!(
                before.iter().all(|m| after.contains(m)),
                "{cuts:?} {length}"
            );
            assert!(after.contains(&s(13.0)), "{cuts:?} {length}: {after:?}");
            check(&normal.0);
            check(&packed.0);
        }
    }
}

#[test]
fn still_lengths_keep_the_keyframes_over_a_still_on_magnetic_tracks() {
    // Music, then a callout that starts with the freeze and fades in over it: a change
    // of the freeze's length goes in at its end, so the fade stays, as on a normal
    // track.
    for magnetic in [false, true] {
        let mut tl = Timeline::with_tracks(2);
        tl.insert_clip(0, screen(1, 0.0, 20.0, 0.0, 60.0)).unwrap();
        let still = tl.freeze_frame(s(5.0), s(3.0)).unwrap()[0];
        tl.insert_clip(1, microphone(3, 0.0, 5.0, 0.0, 60.0))
            .unwrap();
        let mut note = callout(5.0, 13.0);
        note.transform.opacity.set_at(s(0.25), 0.0, true);
        note.transform.opacity.set_at(s(0.75), 1.0, true);
        note.transform.opacity.set_at(s(10.0), 0.5, true);
        note.transform.opacity.keyframes[0].easing = Easing::Linear;
        let note = tl.insert_clip(1, note).unwrap();
        tl.set_magnetic(1, magnetic).unwrap();
        let opacity = |tl: &Timeline, t: f64| {
            let c = tl.clip(note).unwrap();
            c.transform.opacity.at(s(t) - c.start)
        };
        let fade = [5.0, 5.25, 5.5, 5.75];
        let faded: Vec<f32> = fade.iter().map(|t| opacity(&tl, *t)).collect();
        assert_eq!(faded, [0.0, 0.0, 0.5, 1.0]);
        for (length, end) in [(1.0, 16.0), (5.0, 20.0)] {
            let mut changed = tl.clone();
            changed.set_still_length(still, s(length)).unwrap();
            assert_eq!(layout(&changed, 1), [(0.0, 5.0), (5.0, end)], "{magnetic}");
            let shown: Vec<f32> = fade.iter().map(|t| opacity(&changed, *t)).collect();
            assert_eq!(shown, faded, "{magnetic} {length}");
            // The keyframe over the video after the freeze moves with it.
            let keys = &changed.clip(note).unwrap().transform.opacity.keyframes;
            let times: Vec<f64> = keys.iter().map(|k| k.time.as_seconds()).collect();
            assert_eq!(times, [0.25, 0.75, 7.0 + length], "{magnetic} {length}");
            check(&changed);
        }
    }
}

/// A timeline of five tracks, some of them magnetic, with random recordings, their
/// microphone, webcams, music, callouts and colors (some of them animated; with gaps
/// on the other tracks).
fn random_timeline(rng: &mut Rng) -> Timeline {
    let mut tl = Timeline::with_tracks(5);
    for track in 0..5 {
        let mut t = Time::ZERO;
        for _ in 0..1 + rng.below(4) {
            t += frame() * [0, 0, 15, 30][rng.below(4)];
            let duration = frame() * (1 + rng.below(120)) as i64;
            let from = rng.below(30) as f64;
            let clip = match rng.below(6) {
                0 => screen(1, 0.0, 1.0, from, 60.0),
                1 => microphone(1, 0.0, 1.0, from, 60.0),
                2 => camera(2, 0.0, 1.0, from, 60.0),
                3 => microphone(3, 0.0, 1.0, from, 60.0),
                4 => callout(0.0, 1.0),
                _ => color(0.0, 1.0),
            };
            let mut clip = Clip {
                start: t,
                duration,
                ..clip
            };
            if clip.is_static() {
                for _ in 0..rng.below(4) {
                    let value = rng.below(5) as f32 / 4.0;
                    clip.transform
                        .opacity
                        .set_at(rng.time(duration), value, true);
                }
            }
            tl.insert_clip(track, clip).unwrap();
            t += duration;
        }
        if rng.below(3) == 0 {
            tl.set_magnetic(track, true).unwrap();
        }
    }
    let end = tl.end();
    tl.add_marker(rng.time(end), "");
    tl
}

#[test]
fn still_length_changes_match_inserting_that_length() {
    let mut rng = Rng(0x0dd5_7111_1e46_7a11);
    let mut tried = [0; 2];
    for case in 0..3_000 {
        let tl = random_timeline(&mut rng);
        let first = frame() * (1 + rng.below(90)) as i64;
        let second = frame() * (1 + rng.below(90)) as i64;
        if first == second {
            continue;
        }
        let all = tl.all_clip_ids();
        let id = all[rng.below(all.len())];
        let edge = if rng.below(2) == 0 {
            Edge::Start
        } else {
            Edge::End
        };
        // Often at a cut, where the time goes into a clip next to it on magnetic tracks.
        let at = if rng.below(3) == 0 {
            let clip = tl.clip(all[rng.below(all.len())]).unwrap();
            [clip.start, clip.end()][rng.below(2)]
        } else {
            rng.time(tl.end())
        };
        let differ = |a: &Timeline, b: &Timeline| {
            let tracks = |tl: &Timeline| -> Vec<_> {
                (0..tl.tracks.len())
                    .map(|i| (ids(tl, i), layout(tl, i)))
                    .collect()
            };
            format!("case {case}:\n{:?}\n{:?}", tracks(a), tracks(b))
        };
        // Freeze Frame with one length, then the other one.
        let (mut a, mut b) = (tl.clone(), tl.clone());
        if let Ok(stills) = a.freeze_frame(at, first) {
            b.freeze_frame(at, second).unwrap();
            let still = stills[rng.below(stills.len())];
            a.set_still_length(still, second).unwrap();
            assert!(a == b, "{}", differ(&a, &b));
            tried[0] += 1;
        }
        // The same for Hold First/Last Frame.
        let (mut a, mut b) = (tl.clone(), tl.clone());
        if let Ok(still) = a.hold_frame(id, edge, first, FPS30) {
            b.hold_frame(id, edge, second, FPS30).unwrap();
            a.set_still_length(still, second).unwrap();
            assert!(a == b, "{}", differ(&a, &b));
            tried[1] += 1;
        }
    }
    assert!(tried.iter().all(|n| *n > 500), "{tried:?}");
}

// ---------------------------------------------------------------- partners, shifting

#[test]
fn linked_partners_are_exactly_in_sync() {
    let mut tl = Timeline::with_tracks(5);
    let rec = tl.insert_clip(0, screen(1, 0.0, 4.0, 1.0, 10.0)).unwrap();
    let mic = tl
        .insert_clip(1, microphone(1, 0.0, 4.0, 1.0, 10.0))
        .unwrap();
    tl.insert_clip(2, microphone(1, 0.0, 4.0, 1.5, 10.0))
        .unwrap();
    tl.insert_clip(2, microphone(1, 5.0, 4.0, 1.0, 10.0))
        .unwrap();
    tl.insert_clip(3, microphone(2, 0.0, 4.0, 1.0, 10.0))
        .unwrap();
    let locked = tl
        .insert_clip(4, microphone(1, 0.0, 4.0, 1.0, 10.0))
        .unwrap();
    tl.tracks[4].locked = true;
    assert_eq!(tl.linked_partners(&[rec]), [mic]);
    assert_eq!(tl.linked_partners(&[mic]), [rec]);
    assert!(
        tl.linked_partners(&[rec, mic]).is_empty(),
        "already selected"
    );
    assert!(!tl.linked_partners(&[rec]).contains(&locked));
    tl.set_speed(&[mic], x(2.0), None).unwrap();
    assert!(tl.linked_partners(&[rec]).is_empty(), "no longer in sync");
}

#[test]
fn clips_of_one_recording_change_speed_together() {
    // The screen, its microphone and the webcam of one recording; the webcam file is a
    // frame longer. Another file at the same place does not belong to the recording.
    let mut tl = Timeline::with_tracks(4);
    let link = tl.new_link_id();
    let linked = |clip: Clip| Clip {
        link: Some(link),
        ..clip
    };
    let rec = tl
        .insert_clip(0, linked(screen(1, 1.0, 4.0, 0.0, 4.0)))
        .unwrap();
    let mic = tl
        .insert_clip(1, linked(microphone(1, 1.0, 4.0, 0.0, 4.0)))
        .unwrap();
    let longer = 4.0 + frame().as_seconds();
    let cam = tl
        .insert_clip(2, linked(camera(2, 1.0, longer, 0.0, longer)))
        .unwrap();
    tl.insert_clip(3, camera(3, 1.0, 4.0, 0.0, 4.0)).unwrap();
    assert_eq!(tl.linked_partners(&[rec]), [mic, cam]);
    assert_eq!(tl.linked_partners(&[cam]), [rec, mic]);
    let group = [vec![rec], tl.linked_partners(&[rec])].concat();
    // The same speed for all of them, each with its own media.
    let in_sync = |tl: &Timeline| {
        let (r, c) = (tl.clip(rec).unwrap(), tl.clip(cam).unwrap());
        assert_eq!(
            (c.start, c.source_in, c.speed),
            (r.start, r.source_in, r.speed)
        );
        let missing = s(longer) - c.source_span();
        assert!(
            missing >= Time::ZERO && missing <= Time(10),
            "the whole webcam file"
        );
    };
    tl.set_speed(&group, x(2.0), None).unwrap();
    in_sync(&tl);
    assert_eq!(tl.linked_partners(&[rec]), [mic, cam]);
    // Dragging the end with Ctrl: the webcam keeps the speed of the dragged clip.
    tl.retime_edge(&group, Edge::End, s(2.0)).unwrap();
    assert_eq!(tl.clip(rec).unwrap().speed, x(4.0));
    in_sync(&tl);
    tl.retime_edge(&group, Edge::Start, s(0.5)).unwrap();
    in_sync(&tl);
    assert_eq!(tl.clip(rec).unwrap().end(), s(2.0));
    check(&tl);
    // Moving one part moves the recording; unlinked and moved apart, the webcam is no
    // longer in sync.
    let start = tl.clip(rec).unwrap().start;
    tl.move_clips(&[cam], s(1.0), 0).unwrap();
    assert_eq!(tl.clip(rec).unwrap().start, start + s(1.0));
    assert_eq!(tl.linked_partners(&[rec]), [mic, cam]);
    tl.unlink_clips(&[cam]).unwrap();
    tl.move_clips(&[cam], s(1.0), 0).unwrap();
    assert_eq!(tl.clip(rec).unwrap().start, start + s(1.0));
    tl.clip_mut(cam).unwrap().auto_sync_disabled = false;
    assert_eq!(tl.linked_partners(&[rec]), [mic]);
}

#[test]
fn links_stay_on_split_and_detached_clips_and_copies_get_their_own() {
    let mut tl = Timeline::with_tracks(2);
    let link = tl.new_link_id();
    let rec = tl
        .insert_clip(
            0,
            Clip {
                link: Some(link),
                ..screen(1, 0.0, 4.0, 0.0, 10.0)
            },
        )
        .unwrap();
    let cam = tl
        .insert_clip(
            1,
            Clip {
                link: Some(link),
                ..camera(2, 0.0, 4.0, 0.0, 10.0)
            },
        )
        .unwrap();
    let rights = tl.split(&[rec, cam], s(2.0)).unwrap();
    for id in [rec, cam, rights[0], rights[1]] {
        assert_eq!(tl.clip(id).unwrap().link, Some(link));
    }
    assert_eq!(tl.linked_partners(&[rights[0]]), [rights[1]]);
    let audio = tl.detach_audio(rec).unwrap();
    assert_eq!(tl.clip(audio).unwrap().link, Some(link));
    assert_eq!(tl.clip(rec).unwrap().link, Some(link));
    // Copying a part copies the parts of the recording playing with it (the webcam and
    // the detached sound). The copies belong together, but not to the original.
    let content = tl.copy_clips(&[rec, rights[0]]);
    assert_eq!(content.clips.len(), 5);
    let pasted = tl.paste(&content, s(20.0), 0).unwrap();
    let links: Vec<_> = pasted.iter().map(|id| tl.clip(*id).unwrap().link).collect();
    assert!(links[0].is_some() && links[0] != Some(link));
    assert!(links.iter().all(|l| *l == links[0]));
    let copy = |original: ClipId| {
        let index = content.clips.iter().position(|(_, c)| c.id == original);
        pasted[index.unwrap()]
    };
    let mut partners = tl.linked_partners(&[copy(rec)]);
    partners.sort();
    let mut expected = vec![copy(cam), copy(audio)];
    expected.sort();
    assert_eq!(partners, expected);
    assert_eq!(tl.linked_partners(&[copy(rights[0])]), [copy(rights[1])]);
    check(&tl);
}

#[test]
fn shifting_moves_stretches_and_fails_without_changes() {
    let mut tl = Timeline::with_tracks(3);
    tl.insert_clip(0, screen(1, 0.0, 4.0, 0.0, 10.0)).unwrap();
    tl.insert_clip(0, color(5.0, 1.0)).unwrap();
    tl.insert_clip(1, callout(1.0, 2.0)).unwrap();
    tl.insert_clip(2, color(2.0, 1.0)).unwrap();
    tl.tracks[2].locked = true;
    tl.add_marker(s(1.0), "");
    tl.add_marker(s(2.0), "");
    tl.shift_from(s(2.0), s(2.0), s(1.0), &[]).unwrap();
    assert_eq!(
        layout(&tl, 0),
        [(0.0, 4.0), (6.0, 7.0)],
        "media crossing stays"
    );
    assert_eq!(layout(&tl, 1), [(1.0, 4.0)], "static clips stretch");
    assert_eq!(layout(&tl, 2), [(2.0, 3.0)], "locked tracks stay");
    let markers: Vec<Time> = tl.markers.iter().map(|m| m.time).collect();
    assert_eq!(markers, [s(1.0), s(3.0)]);
    tl.shift_from(s(2.0), s(2.0), s(-0.5), &[]).unwrap();
    assert_eq!(layout(&tl, 0), [(0.0, 4.0), (5.5, 6.5)]);
    assert_eq!(layout(&tl, 1), [(1.0, 3.5)]);
    let before = tl.clone();
    assert_eq!(
        tl.shift_from(s(2.0), s(2.0), s(-2.0), &[]),
        Err(EditError::Overlap)
    );
    assert_eq!(tl, before);
    assert_eq!(
        tl.shift_from(s(0.5), s(0.5), s(-1.5), &[]),
        Err(EditError::InvalidTime)
    );
    assert_eq!(tl, before);
    // Removed time takes the part of a static clip in it, also from its start.
    tl.shift_from(s(1.5), s(1.5), s(-1.0), &[]).unwrap();
    assert_eq!(layout(&tl, 1), [(0.5, 2.5)]);
    check(&tl);
}

#[test]
fn shifting_magnetic_tracks_keeps_their_order() {
    let mut tl = Timeline::with_tracks(1);
    tl.insert_clip(0, microphone(3, 0.0, 4.5, 0.0, 60.0))
        .unwrap();
    tl.insert_clip(0, callout(4.5, 3.0)).unwrap();
    tl.insert_clip(0, color(7.5, 0.5)).unwrap();
    tl.set_magnetic(0, true).unwrap();
    let order = ids(&tl, 0);
    // Nothing fills new time there: only static clips over it change.
    tl.shift_from(s(4.0), s(4.0), s(1.0), &[]).unwrap();
    assert_eq!(layout(&tl, 0), [(0.0, 4.5), (4.5, 7.5), (7.5, 8.0)]);
    tl.shift_from(s(5.0), s(5.0), s(1.0), &[]).unwrap();
    assert_eq!(layout(&tl, 0), [(0.0, 4.5), (4.5, 8.5), (8.5, 9.0)]);
    // Removing time from 5 s to 6 s: the callout spans all of it.
    tl.shift_from(s(5.0), s(6.0), s(-1.0), &[]).unwrap();
    assert_eq!(layout(&tl, 0), [(0.0, 4.5), (4.5, 7.5), (7.5, 8.0)]);
    tl.shift_from(s(4.0), s(8.0), s(-0.5), &[]).unwrap();
    assert_eq!(layout(&tl, 0), [(0.0, 4.5), (4.5, 7.5), (7.5, 8.0)]);
    assert_eq!(ids(&tl, 0), order);
    check(&tl);
}

// ---------------------------------------------------------------- random edits

/// A small deterministic generator (xorshift64*).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    /// A time in `0..max`, on the frame grid three times in four.
    fn time(&mut self, max: Time) -> Time {
        let t = Time((self.next() % max.ticks().max(1) as u64) as i64);
        if self.below(4) == 0 {
            t
        } else {
            FPS30.snap_floor(t)
        }
    }
}

/// Media times every visible output frame shows, per clip id.
fn shown(tl: &Timeline, id: ClipId) -> Vec<(Time, Time)> {
    let clip = tl.clip(id).unwrap();
    let mut out = Vec::new();
    let mut k = FPS30.frame_at(FPS30.snap_ceil(clip.start));
    loop {
        let t = FPS30.time_of_frame(k);
        if t >= clip.end() {
            break;
        }
        out.push((t, clip.source_time(t)));
        k += 1;
    }
    out
}

#[test]
fn random_edits_keep_invariants() {
    random_edits(0x5eed_1234_abcd_0042, &[]);
}

#[test]
fn random_edits_on_magnetic_tracks_keep_invariants() {
    random_edits(0x0bad_cafe_1234_5678, &[1, 3, 4]);
    random_edits(0x7777_0000_aaaa_5555, &[0, 2, 5]);
}

/// Runs 2 000 random edits on [`recording_edit`] with the `magnetic` tracks packed:
/// [`Timeline::validate`] holds after each, splits never change the picture, and no
/// edit changes the order of the clips that stay on a track.
fn random_edits(seed: u64, magnetic: &[usize]) {
    let mut rng = Rng(seed);
    let mut tl = recording_edit();
    tl.insert_clip(0, screen(1, 12.0, 6.0, 10.0, 20.0)).unwrap();
    tl.insert_clip(3, microphone(3, 25.0, 10.0, 20.0, 60.0))
        .unwrap();
    for track in magnetic {
        tl.set_magnetic(*track, true).unwrap();
    }
    let speeds = Speed::STEPS;
    for step in 0..2_000 {
        let order: Vec<Vec<ClipId>> = (0..tl.tracks.len()).map(|i| ids(&tl, i)).collect();
        let end = tl.end().max(s(1.0)) + s(2.0);
        let op = rng.below(11);
        // Stills for their length, playing clips (mostly) for everything else, so the
        // edits keep finding material as stills accumulate.
        let mut wanted = |c: &Clip| (op == 6) == c.is_still() || rng.below(5) == 0;
        let all = tl.all_clip_ids();
        let mut candidates: Vec<ClipId> = all
            .iter()
            .copied()
            .filter(|id| wanted(tl.clip(*id).unwrap()))
            .collect();
        if candidates.is_empty() {
            candidates = all;
        }
        let id = candidates[rng.below(candidates.len())];
        let edge = if rng.below(2) == 0 {
            Edge::Start
        } else {
            Edge::End
        };
        let t = rng.time(end);
        // A time inside the chosen clip, for edits that need one.
        let clip = tl.clip(id).unwrap();
        let inside = (clip.start + rng.time(clip.duration)).min(clip.end() - Time(1));
        // Edges on magnetic tracks follow `t` without a neighbour in the way: near the
        // clip, so that the timeline does not double with every such edit.
        let t = if magnetic.is_empty() {
            t
        } else {
            t.clamp(clip.start - s(5.0), clip.end() + s(5.0))
        };
        let result = match op {
            0 => {
                // Splits never change the picture at any frame time.
                let before = shown(&tl, id);
                let result = tl.split(&[id], inside).map(|_| ());
                if result.is_ok() {
                    for (time, st) in before {
                        let track = tl.find(id).unwrap().track;
                        let part = tl.tracks[track].clip_at(time).unwrap();
                        let difference = part.source_time(time) - st;
                        assert!(difference.abs() <= Time(1), "step {step}");
                    }
                }
                result
            }
            1 => tl.trim_start(id, t).map(|_| ()),
            2 => tl.trim_end(id, t).map(|_| ()),
            3 => tl.extend_edge(id, edge, t, FPS30).map(|_| ()),
            4 => {
                let speed = if rng.below(3) == 0 {
                    Speed::from_ppm(100_000 + rng.below(9_900_001) as u32)
                } else {
                    speeds[rng.below(speeds.len())]
                };
                let grid = (rng.below(2) == 0).then_some(FPS30);
                let mut group = vec![id];
                group.extend(tl.linked_partners(&[id]));
                tl.set_speed(&group, speed, grid)
            }
            5 => tl
                .freeze_frame(inside, FPS30.time_of_frame(1 + rng.below(90) as i64))
                .map(|_| ()),
            6 => {
                let length = FPS30.time_of_frame(1 + rng.below(90) as i64);
                tl.set_still_length(id, length)
            }
            7 => {
                let length = FPS30.time_of_frame(1 + rng.below(60) as i64);
                // With its partners, as when the whole recording is selected.
                let mut group = vec![id];
                group.extend(tl.linked_partners(&[id]));
                tl.hold_frames(&group, edge, length, FPS30).map(|_| ())
            }
            8 => {
                let mut group = vec![id];
                group.extend(tl.linked_partners(&[id]));
                tl.retime_edge(&group, edge, t).map(|_| ())
            }
            9 => tl.delete_range(inside, inside + s(0.5), None, true),
            _ => {
                // More of the recording at the end, so there is always some to edit.
                let start = tl.end().as_seconds();
                let from = rng.below(15) as f64;
                tl.insert_clip(0, screen(1, start, 3.0, from, 20.0))
                    .and_then(|_| tl.insert_clip(1, microphone(1, start, 3.0, from, 20.0)))
                    .map(|_| ())
            }
        };
        if let Err(err) = &result {
            assert!(
                matches!(
                    err,
                    EditError::Nothing
                        | EditError::Overlap
                        | EditError::SourceTooShort
                        | EditError::InvalidTime
                ),
                "step {step} op {op}: {err:?}"
            );
        }
        if let Err(problem) = tl.validate() {
            panic!("step {step} op {op}: {problem}");
        }
        for (track, before) in order.iter().enumerate() {
            let after = ids(&tl, track);
            let kept: Vec<&ClipId> = before.iter().filter(|id| after.contains(id)).collect();
            let now: Vec<&ClipId> = after.iter().filter(|id| before.contains(id)).collect();
            assert_eq!(now, kept, "step {step} op {op}: track {track} reordered");
        }
        for clip in tl.tracks.iter().flat_map(|t| &t.clips) {
            if clip.source_len.is_some() {
                assert!(
                    clip.source_in >= Time::ZERO,
                    "step {step} op {op}: {clip:?}"
                );
            }
        }
    }
}
