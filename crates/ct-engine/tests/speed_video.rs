//! Video of clips at other speeds: export converts every source frame once, the
//! preview plays the export's frames at the export's times and shows its pictures when
//! paused, and playing clips follow edits of their mapping.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;
use std::process::Command;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use ct_engine::TimelinePlayer;
use ct_engine::export::ExportFrames;
use ct_media::{Skip, VideoDecoder, probe};
use ct_model::transition::{Transition, TransitionKind};
use ct_model::{Clip, ClipId, ClipSource, FrameRate, MediaId, MediaItem, Project, Speed, Time};
use ct_render::ImageData;

mod preview;
use preview::Preview;

const SOURCE: FrameRate = FrameRate::FPS_30;
/// Frames of the ramp; frame N has luma 16 + 2N (video luma ends at 235).
const RAMP_FRAMES: i64 = 110;
const SIZE: (u32, u32) = (64, 48);

fn fixture(name: &str, args: &[&str]) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("speed-video-fixtures");
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join(name);
    if !out.exists() {
        // Tests run in parallel: write to a private file and move it into place, so no
        // test ever opens a half-written fixture.
        let tmp = dir
            .join(format!("tmp-{:?}-{name}", std::thread::current().id()).replace(['(', ')'], ""));
        let status = Command::new(ffmpeg_tools::tool("ffmpeg"))
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(args)
            .arg(&tmp)
            .status()
            .unwrap();
        assert!(status.success());
        if std::fs::rename(&tmp, &out).is_err() {
            // Another test was faster (and may have the file open).
            let _ = std::fs::remove_file(&tmp);
        }
    }
    out
}

/// 110 frames at 30 fps (lossless); frame N has luma 16 + 2N.
fn ramp() -> PathBuf {
    static RAMP: OnceLock<PathBuf> = OnceLock::new();
    RAMP.get_or_init(|| {
        fixture(
            "ramp110.mkv",
            &[
                "-f",
                "lavfi",
                "-i",
                "nullsrc=s=64x48:r=30,geq=lum='16+N*2':cb=128:cr=128",
                "-frames:v",
                "110",
                "-c:v",
                "ffv1",
                "-pix_fmt",
                "yuv420p",
            ],
        )
    })
    .clone()
}

/// The gray every ramp frame decodes to.
fn grays() -> &'static [u8] {
    static GRAYS: OnceLock<Vec<u8>> = OnceLock::new();
    GRAYS.get_or_init(|| {
        let mut decoder = VideoDecoder::open(&ramp(), None).unwrap();
        (0..RAMP_FRAMES)
            .map(|n| {
                let frame = decoder.frame_at(SOURCE.time_of_frame(n)).unwrap().unwrap();
                frame.pixel(32, 24)[0]
            })
            .collect()
    })
}

/// The ramp frame a picture shows.
fn shown(image: &ImageData) -> i64 {
    let gray = image.rgba[((24 * image.width + 32) * 4) as usize];
    let (index, distance) = grays()
        .iter()
        .enumerate()
        .map(|(i, g)| (i as i64, g.abs_diff(gray)))
        .min_by_key(|(_, d)| *d)
        .unwrap();
    assert!(distance <= 1, "gray {gray} matches no ramp frame");
    index
}

/// A project with the ramp as media 1 and no clips.
fn ramp_project() -> Project {
    let mut p = Project::default();
    p.settings.canvas = [SIZE.0, SIZE.1];
    let path = ramp();
    let info = probe(&path).unwrap();
    p.media.push(MediaItem {
        id: MediaId(1),
        name: "ramp".into(),
        path,
        info,
        cursor: None,
        provenance: None,
    });
    p
}

/// A clip of the ramp (media 1 of `p`) at `speed`.
fn ramp_clip(p: &Project, start: Time, duration: Time, source_in: Time, speed: Speed) -> Clip {
    let mut clip = Clip::new(
        start,
        duration,
        ClipSource::Media {
            media: MediaId(1),
            video_stream: Some(0),
            audio_stream: None,
        },
        source_in,
        Some(p.media[0].info.duration),
    );
    clip.speed = speed;
    clip
}

/// One clip of the ramp at `speed`, from timeline 0.
fn project(speed: Speed, source_in: Time, duration: Time) -> (Project, ClipId) {
    let mut p = ramp_project();
    let clip = ramp_clip(&p, Time::ZERO, duration, source_in, speed);
    let id = p.timeline.insert_clip(0, clip).unwrap();
    p.timeline.validate().unwrap();
    (p, id)
}

fn clip_mut(p: &mut Project, id: ClipId) -> &mut Clip {
    let r = p.timeline.find(id).unwrap();
    &mut p.timeline.tracks[r.track].clips[r.index]
}

fn wait(player: &mut TimelinePlayer, mut done: impl FnMut(&TimelinePlayer) -> bool) {
    let start = Instant::now();
    loop {
        player.update();
        if done(player) {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(5), "timed out");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// The ramp frame the player shows for `id` at its position, once it has one.
fn paused_frame(player: &mut TimelinePlayer, id: ClipId) -> ImageData {
    wait(player, |p| p.frame(id).is_some() && p.frames_ready());
    player.frame(id).unwrap()
}

#[test]
fn a_29_97_project_samples_a_30_fps_source_at_its_own_frame_times() {
    let speed = Speed::from_factor(1.5);
    let source_in = SOURCE.time_of_frame(7);
    let (mut p, id) = project(speed, source_in, Time::from_seconds(2.0));
    p.settings.frame_rate = FrameRate::FPS_29_97;
    let mut frames = ExportFrames::new((128, 96));
    let mut reference = VideoDecoder::open(&ramp(), None).unwrap();
    for k in 0..59 {
        let t = FrameRate::FPS_29_97.time_of_frame(k);
        // Output frame k shows the media at source_in + ⌊1.5 · t⌋.
        let s = source_in + Time(t.ticks() * 3 / 2);
        let expected = reference.frame_at(s).unwrap().unwrap();
        let expected = shown(&ImageData {
            key: 0,
            serial: 0,
            width: expected.width,
            height: expected.height,
            rgba: Arc::new(expected.rgba),
        });
        let image = frames.frame(&p, id, t).unwrap();
        assert_eq!(shown(&image), expected, "output frame {k}");
        // Whole source frames: 1.5 × 30000/1001 / 30 source frames per output frame.
        let ideal = 7.0 + k as f64 * 1.5 * 1001.0 / 1000.0;
        assert!(
            (expected as f64 - ideal).abs() < 1.0,
            "{k}: {expected} {ideal}"
        );
    }
}

#[test]
fn paused_previews_show_the_exported_picture_at_any_speed() {
    for factor in [0.5, 3.0, 10.0] {
        let speed = Speed::from_factor(factor);
        let source_in = SOURCE.time_of_frame(5);
        let (p, id) = project(speed, source_in, Time::from_millis(300));
        let mut player = TimelinePlayer::new(Arc::new(p.clone()), None, || {});
        let mut frames = ExportFrames::new((128, 96));
        for t in [0.0, 0.051, 0.15, 0.2833, 0.299] {
            let t = Time::from_seconds(t);
            player.seek(t);
            let preview = paused_frame(&mut player, id);
            let export = frames.frame(&p, id, t).unwrap();
            assert_eq!(
                (preview.width, preview.height),
                (export.width, export.height)
            );
            assert!(
                preview.rgba == export.rgba,
                "{factor}× at {t:?}: frame {} instead of {}",
                shown(&preview),
                shown(&export)
            );
            // The frame at the mapped media time (MKV rounds timestamps to 1 ms, so a
            // frame may start up to half of that early).
            let s = source_in + speed.source_len(t);
            let expected = [s, s + Time::from_millis(1)].map(|s| SOURCE.frame_at(s));
            assert!(
                expected.contains(&shown(&export)),
                "{factor}× at {t:?}: frame {} instead of {expected:?}",
                shown(&export)
            );
        }
    }
}

/// Plays `player` for `length` of its clock, calling `each` with the position and the
/// shown ramp frame after every update.
fn play_for(player: &mut Preview, id: ClipId, length: Duration, each: impl FnMut(Time, i64)) {
    player.play();
    watch(player, id, length, each);
}

/// Updates `player` until it has played for `length` of its clock (or stopped),
/// calling `each` like [`play_for`].
fn watch(player: &mut Preview, id: ClipId, length: Duration, mut each: impl FnMut(Time, i64)) {
    let length = Time::from_seconds(length.as_secs_f64());
    let mut played = Time::ZERO;
    while played < length && player.is_playing() {
        let (t, step) = player.tick();
        played += step;
        if let Some(image) = player.frame(id) {
            each(t, shown(&image));
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// The ramp frame export shows of clip `id` at each project frame (by index) in
/// `from..to`.
fn exported(p: &Project, id: ClipId, from: Time, to: Time) -> BTreeMap<i64, i64> {
    let rate = p.settings.frame_rate;
    let mut frames = ExportFrames::new((128, 96));
    (rate.frame_at(from)..)
        .map(|k| (k, rate.time_of_frame(k)))
        .skip_while(|(_, t)| *t < from)
        .take_while(|(_, t)| *t < to)
        .map(|(k, t)| (k, shown(&frames.frame(p, id, t).unwrap())))
        .collect()
}

#[test]
fn playing_faster_shows_the_exported_frames() {
    // At 3× output frame k shows ramp frame 3k: the preview shows those and no others.
    let (p, id) = project(Speed::from_factor(3.0), Time::ZERO, Time::from_seconds(1.2));
    let mut player = Preview::new(p);
    paused_frame(&mut player, id);
    let mut seen = Vec::new();
    play_for(&mut player, id, Duration::from_millis(900), |_, frame| {
        if seen.last() != Some(&frame) {
            seen.push(frame);
        }
    });
    assert!(seen.len() >= 10, "{seen:?}");
    assert!(seen.windows(2).all(|w| w[0] < w[1]), "{seen:?}");
    assert!(seen.iter().all(|n| n % 3 == 0), "{seen:?}");
}

#[test]
fn playing_into_clips_off_the_frame_grid_shows_only_exported_frames() {
    // The clip starts between two project frames and its in point lies between two
    // media frames. From its first picture on, the preview shows only frames export
    // shows of it (none from before the in point), in order.
    let rates = [
        FrameRate::FPS_23_976,
        FrameRate::FPS_29_97,
        FrameRate::FPS_30,
        FrameRate::FPS_60,
    ];
    // The cases run side by side: which frames are shown does not depend on timing.
    std::thread::scope(|s| {
        for rate in rates {
            for factor in [1.37, 2.0, 4.0, 10.0] {
                s.spawn(move || {
                    let mut p = ramp_project();
                    p.settings.frame_rate = rate;
                    let clip = ramp_clip(
                        &p,
                        Time::from_millis(123),
                        Time::from_millis(250),
                        SOURCE.time_of_frame(20) + Time::from_millis(3),
                        Speed::from_factor(factor),
                    );
                    let id = p.timeline.insert_clip(0, clip).unwrap();
                    let clip = p.timeline.clip(id).unwrap().clone();
                    let exported: BTreeSet<i64> = exported(&p, id, clip.start, clip.end())
                        .into_values()
                        .collect();
                    let mut player = Preview::new(p);
                    player.seek(Time::from_millis(50));
                    let mut seen = Vec::new();
                    play_for(&mut player, id, Duration::from_millis(350), |t, frame| {
                        if t >= clip.start && t < clip.end() && seen.last() != Some(&frame) {
                            seen.push(frame);
                        }
                    });
                    let case = format!("{} fps at {factor}×", rate.label());
                    assert!(!seen.is_empty(), "{case}: never shown");
                    assert!(
                        seen.iter().all(|f| exported.contains(f)),
                        "{case}: showed {seen:?}, export shows {exported:?}"
                    );
                    assert!(seen.windows(2).all(|w| w[0] < w[1]), "{case}: {seen:?}");
                });
            }
        }
    });
}

#[test]
fn resuming_between_project_frames_never_steps_back() {
    // Paused between two project frames, the preview shows the media at that very time.
    // Playing on continues with the next frame export shows, never an earlier one.
    for (factor, at, duration) in [(2.0, 0.6, 1.2), (3.0, 0.6, 1.2), (10.0, 0.1, 0.33)] {
        let speed = Speed::from_factor(factor);
        let (mut p, id) = project(speed, Time::ZERO, Time::from_seconds(duration));
        p.settings.frame_rate = FrameRate::FPS_23_976;
        let clip = p.timeline.clip(id).unwrap().clone();
        let exported: BTreeSet<i64> = exported(&p, id, clip.start, clip.end())
            .into_values()
            .collect();
        let mut player = Preview::new(p);
        player.seek(Time::from_seconds(at));
        let mut seen = vec![shown(&paused_frame(&mut player, id))];
        play_for(&mut player, id, Duration::from_millis(150), |_, frame| {
            if seen.last() != Some(&frame) {
                seen.push(frame);
            }
        });
        assert!(seen.len() >= 3, "{factor}×: {seen:?}");
        assert!(seen.windows(2).all(|w| w[0] < w[1]), "{factor}×: {seen:?}");
        assert!(
            seen[1..].iter().all(|f| exported.contains(f)),
            "{factor}×: showed {seen:?}, export shows {exported:?}"
        );
    }
}

/// How playing reaches the fast clip in [`playing_never_shows_a_frame_before_export_does`].
#[derive(Debug, Clone, Copy, PartialEq)]
enum Reach {
    /// Playing across the cut into it; the cut lies on a project frame or between two.
    Enter { off_grid: bool },
    /// Paused within it, on a project frame or between two, then playing on.
    Resume { off_grid: bool },
    /// Seeking to one of its project frames while playing.
    Seek,
}

#[test]
fn playing_never_shows_a_frame_before_export_does() {
    // A 1× clip runs up to the cut, a faster clip follows. However playing reaches the
    // fast clip, the preview starts with the picture export shows at the playhead (or
    // with the paused picture, paused between two project frames) and then shows each
    // frame from the project frame on at which export shows it: never earlier, and at
    // most `LAG` later.
    const LAG: Time = Time::from_millis(100);
    let reaches = [
        Reach::Enter { off_grid: false },
        Reach::Enter { off_grid: true },
        Reach::Resume { off_grid: false },
        Reach::Resume { off_grid: true },
        Reach::Seek,
    ];
    let rates = [FrameRate::FPS_23_976, FrameRate::FPS_30, FrameRate::FPS_60];
    // The rates run side by side; the allowed lag absorbs the extra load.
    let wrong: Vec<String> = std::thread::scope(|s| {
        let runs = rates.map(|rate| {
            s.spawn(move || {
                let mut wrong = Vec::new();
                for factor in [2.0, 4.0] {
                    for reach in reaches {
                        if let Err(found) = play_into_fast_clip(rate, factor, reach, LAG) {
                            let case = format!("{} fps at {factor}×, {reach:?}", rate.label());
                            wrong.push(format!("{case}: {found}"));
                        }
                    }
                }
                wrong
            })
        });
        runs.into_iter()
            .flat_map(|run| run.join().unwrap())
            .collect()
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// One case of [`playing_never_shows_a_frame_before_export_does`]: what was wrong, if
/// anything.
fn play_into_fast_clip(
    rate: FrameRate,
    factor: f64,
    reach: Reach,
    lag: Time,
) -> Result<(), String> {
    let mut p = ramp_project();
    p.settings.frame_rate = rate;
    let between = rate.frame_duration() * 2 / 5;
    let mut cut = rate.time_of_frame(15);
    if reach == (Reach::Enter { off_grid: true }) {
        cut += between;
    }
    let outgoing = ramp_clip(&p, Time::ZERO, cut, SOURCE.time_of_frame(60), Speed::NORMAL);
    let incoming = ramp_clip(
        &p,
        cut,
        rate.time_of_frame(16),
        SOURCE.time_of_frame(10),
        Speed::from_factor(factor),
    );
    p.timeline.insert_clip(0, outgoing).unwrap();
    let id = p.timeline.insert_clip(0, incoming).unwrap();
    p.timeline.validate().unwrap();
    let clip = p.timeline.clip(id).unwrap().clone();
    let exported = exported(&p, id, clip.start, clip.end());
    let mut player = Preview::new(p);
    // The picture playing may start with besides export's: the clip's first exported
    // frame from its start on, or the paused one.
    let mut held = None;
    let mut samples = Vec::new();
    let mut keep = |t: Time, frame: i64| {
        if t >= clip.start && t < clip.end() {
            samples.push((t, frame));
        }
    };
    match reach {
        Reach::Enter { .. } => {
            held = exported.values().next().copied();
            player.seek(cut - Time::from_millis(150));
            wait(&mut player, TimelinePlayer::frames_ready);
            play_for(&mut player, id, Duration::from_millis(400), keep);
        }
        Reach::Resume { off_grid } => {
            let mut at = rate.time_of_frame(18);
            if off_grid {
                at += between;
            }
            player.seek(at);
            held = Some(shown(&paused_frame(&mut player, id)));
            play_for(&mut player, id, Duration::from_millis(200), keep);
        }
        Reach::Seek => {
            player.seek(cut + Time::from_millis(5));
            paused_frame(&mut player, id);
            play_for(&mut player, id, Duration::from_millis(40), |_, _| {});
            let before = shown(&player.frame(id).unwrap());
            player.seek(rate.time_of_frame(20));
            // The picture from before the seek stays until the new one is decoded.
            let mut sought = false;
            watch(&mut player, id, Duration::from_millis(200), |t, frame| {
                sought |= frame != before;
                if sought {
                    keep(t, frame);
                }
            });
        }
    }
    if samples.is_empty() {
        return Err("the clip was never shown".into());
    }
    let mut last = None;
    for (t, frame) in samples {
        let now = exported.get(&rate.frame_at(t)).copied();
        let earliest = exported.get(&rate.frame_at(t - lag)).copied();
        let at = format!(
            "{:.4} s (export shows {now:?}, earlier {earliest:?})",
            t.as_seconds()
        );
        if Some(frame) > now.max(held) {
            return Err(format!("frame {frame} too early at {at}; held {held:?}"));
        }
        if earliest.is_some_and(|e| frame < e) {
            return Err(format!("frame {frame} too late at {at}"));
        }
        if Some(frame) != held && !exported.values().any(|&f| f == frame) {
            return Err(format!(
                "frame {frame} at {at} is not exported: {exported:?}"
            ));
        }
        if last.is_some_and(|l| frame < l) {
            return Err(format!("frame {frame} after {last:?} at {at}"));
        }
        last = Some(frame);
    }
    Ok(())
}

#[test]
fn clips_faster_than_normal_play_on_after_a_transition_into_them() {
    // A 2× clip from the start of its media after a 1 s fade: in the first half of the
    // fade its mapping stays at the media's first frame, and from the cut on the
    // preview plays the frames export shows, in time. Playing starts within the fade,
    // and a seek while playing lands in it again.
    let mut p = ramp_project();
    let fade = Some(Transition {
        easing: None,
        kind: TransitionKind::Fade,
        duration: Time::from_seconds(1.0),
    });
    let second = Time::from_seconds(1.0);
    let mut outgoing = ramp_clip(&p, Time::ZERO, second, second * 2, Speed::NORMAL);
    outgoing.transitions.end = fade;
    let mut incoming = ramp_clip(&p, second, second, Time::ZERO, Speed::from_factor(2.0));
    incoming.transitions.start = fade;
    p.timeline.insert_clip(0, outgoing).unwrap();
    let id = p.timeline.insert_clip(0, incoming).unwrap();
    p.timeline.validate().unwrap();
    assert!(p.timeline.tracks[0].transition_between(0).is_some());
    let rate = p.settings.frame_rate;
    // The incoming clip is visible from the middle of the fade.
    let exported = exported(&p, id, Time::from_seconds(0.5), Time::from_seconds(2.0));
    let mut player = Preview::new(p);
    player.seek(Time::from_seconds(0.6));
    paused_frame(&mut player, id);
    let mut late = Vec::new();
    let mut check = |t: Time, frame: i64| {
        // What export shows now, or at most two project frames ago.
        let k = rate.frame_at(t);
        if (k - 2..=k).all(|k| exported.get(&k) != Some(&frame)) {
            late.push((t.as_seconds(), frame, exported.get(&k).copied()));
        }
    };
    play_for(&mut player, id, Duration::from_millis(850), &mut check);
    let before = shown(&player.frame(id).unwrap());
    player.seek(Time::from_seconds(0.75));
    // The picture from before the seek stays until the new one is decoded.
    let mut sought = false;
    watch(&mut player, id, Duration::from_millis(750), |t, frame| {
        sought |= frame != before;
        if sought {
            check(t, frame);
        }
    });
    assert!(
        late.is_empty(),
        "(time, shown, exported) behind export: {late:?}"
    );
}

#[test]
fn playing_at_4x_keeps_up_with_the_clock() {
    let speed = Speed::from_factor(4.0);
    let (p, id) = project(speed, Time::ZERO, Time::from_millis(900));
    let mut player = Preview::new(p);
    paused_frame(&mut player, id);
    let mut last = 0;
    let mut distinct = 0;
    play_for(&mut player, id, Duration::from_millis(500), |t, frame| {
        assert!(frame >= last, "frame {frame} after {last}");
        if frame != last {
            distinct += 1;
        }
        last = frame;
        let clock = SOURCE.frame_at(speed.source_len(t));
        assert!(
            (frame - clock).abs() <= 8,
            "shown frame {frame}, clock frame {clock}"
        );
    });
    assert!(distinct >= 5, "{distinct} frames shown");
}

/// Plays the clip, applies `edit` after 300 ms and checks that within 0.5 s the
/// shown frame follows the clip's new mapping (and keeps following it).
fn follows_edit(speed: Speed, source_in: Time, edit: impl FnOnce(&mut Clip)) {
    let (mut p, id) = project(speed, source_in, Time::from_millis(1_500));
    let mut player = Preview::new(p.clone());
    paused_frame(&mut player, id);
    play_for(&mut player, id, Duration::from_millis(300), |_, _| {});
    edit(clip_mut(&mut p, id));
    p.timeline.validate().unwrap();
    let clip = p.timeline.clip(id).unwrap().clone();
    player.set_project(Arc::new(p));
    // Times since the edit on the preview's clock.
    let mut since = Time::ZERO;
    let mut followed: Option<Time> = None;
    let mut off = Vec::new();
    while since < Time::from_millis(800) {
        let (t, step) = player.tick();
        since += step;
        let expected = SOURCE.frame_at(clip.source_time(t));
        if let Some(frame) = player.frame(id).map(|image| shown(&image)) {
            let close = (frame - expected).abs() <= 3;
            match followed {
                None if close => followed = Some(since),
                Some(_) if !close => off.push((frame, expected)),
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let followed = followed.expect("the preview never followed the edit");
    assert!(followed < Time::from_millis(500), "after {followed:?}");
    assert!(off.is_empty(), "lost the mapping again: {off:?}");
}

#[test]
fn playing_clips_follow_a_change_of_speed() {
    follows_edit(Speed::from_factor(2.0), Time::ZERO, |clip| {
        clip.speed = Speed::from_factor(0.5);
    });
    follows_edit(Speed::NORMAL, Time::ZERO, |clip| {
        clip.speed = Speed::from_factor(2.0);
    });
}

#[test]
fn playing_clips_follow_a_moved_source_in() {
    follows_edit(Speed::NORMAL, Time::from_seconds(1.5), |clip| {
        clip.source_in = Time::from_seconds(0.5);
    });
}

#[test]
fn stills_do_not_change_while_playing() {
    let (p, id) = project(
        Speed::STILL,
        SOURCE.time_of_frame(30),
        Time::from_seconds(1.0),
    );
    let mut player = Preview::new(p);
    let first = paused_frame(&mut player, id);
    assert_eq!(shown(&first), 30);
    play_for(&mut player, id, Duration::from_millis(300), |_, frame| {
        assert_eq!(frame, 30)
    });
    assert_eq!(player.frame(id).unwrap().serial, first.serial);
}

#[test]
fn exports_convert_every_source_frame_once() {
    let output = |p: &Project, id: ClipId, frames: &mut ExportFrames| {
        (0..60)
            .map(|k| frames.frame(p, id, SOURCE.time_of_frame(k)).unwrap())
            .collect::<Vec<_>>()
    };
    // A still of 2 s: one picture, uploaded once.
    let (p, id) = project(
        Speed::STILL,
        SOURCE.time_of_frame(30),
        Time::from_seconds(2.0),
    );
    let mut frames = ExportFrames::new((128, 96));
    let images = output(&p, id, &mut frames);
    assert!(images.iter().all(|i| shown(i) == 30));
    assert!(images.iter().all(|i| i.serial == images[0].serial));
    assert_eq!(frames.conversions(), 1);
    // Slow motion: 2 s at 0.25× play 15 source frames, each 4 output frames long.
    let (p, id) = project(
        Speed::from_factor(0.25),
        Time::ZERO,
        Time::from_seconds(2.0),
    );
    let mut frames = ExportFrames::new((128, 96));
    let images = output(&p, id, &mut frames);
    for (k, image) in images.iter().enumerate() {
        assert_eq!(shown(image), k as i64 / 4, "output frame {k}");
        assert_eq!(image.serial, images[k / 4 * 4].serial, "output frame {k}");
    }
    let mut serials: Vec<u64> = images.iter().map(|i| i.serial).collect();
    serials.dedup();
    assert_eq!(serials.len(), 15);
    assert_eq!(frames.conversions(), 15);
}

/// A screen-recording-like H.264 file: the test pattern with a frame counter (and
/// `extra` filters), 30 fps, a keyframe every 2 s (as the recorder writes them).
fn recording(name: &str, size: &str, seconds: u32, extra: &str) -> PathBuf {
    let source = format!(
        "testsrc2=s={size}:r=30:d={seconds}{extra},\
         drawtext=fontfile='C\\:/Windows/Fonts/arial.ttf':text='%{{frame_num}}':\
         fontsize=h/8:x=w/20:y=h/20:fontcolor=white:box=1:boxcolor=black"
    );
    fixture(
        name,
        &[
            "-f", "lavfi", "-i", &source, "-c:v", "libx264", "-preset", "veryfast", "-g", "60",
            "-pix_fmt", "yuv420p",
        ],
    )
}

struct Measured {
    /// Distinct frames shown per second.
    rate: f64,
    /// Largest lag of the shown frame behind the clock, in timeline seconds.
    lag: f64,
    /// Share of the shown frames that are keyframes.
    keyframes: f64,
}

impl std::fmt::Display for Measured {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{:.1} frames/s, lag up to {:.3} s, {:.0} % keyframes",
            self.rate,
            self.lag,
            self.keyframes * 100.0
        )
    }
}

/// Plays `path` at `speed` for `wall` with previews of `max_size` (the canvas in
/// physical pixels), the UI updating at about 60 Hz.
fn measure(path: &Path, speed: Speed, wall: Duration, max_size: (u32, u32)) -> Measured {
    let mut p = Project::default();
    let info = probe(path).unwrap();
    let length = info.duration;
    p.media.push(MediaItem {
        id: MediaId(1),
        name: "recording".into(),
        path: path.to_owned(),
        info,
        cursor: None,
        provenance: None,
    });
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_seconds(wall.as_secs_f64() + 0.2),
        ClipSource::Media {
            media: MediaId(1),
            video_stream: Some(0),
            audio_stream: None,
        },
        Time::ZERO,
        Some(length),
    );
    clip.speed = speed;
    let id = p.timeline.insert_clip(0, clip).unwrap();
    p.timeline.validate().unwrap();
    let clip = p.timeline.clip(id).unwrap().clone();
    // Timestamps of the keyframes within the clip.
    let mut keys = Vec::new();
    let mut decoder = VideoDecoder::open(path, None).unwrap();
    decoder.set_skip(Skip::NonKey);
    decoder.seek(Time::ZERO).unwrap();
    while let Some(frame) = decoder.next_frame().unwrap() {
        keys.push(frame.pts);
        if frame.pts > clip.source_out() {
            break;
        }
    }
    let mut player = TimelinePlayer::new(Arc::new(p), None, || {});
    player.set_max_frame_size(Some(max_size));
    paused_frame(&mut player, id);
    player.play();
    let start = Instant::now();
    let mut shown = None;
    let mut changes = 0;
    let mut keyframes = 0;
    let mut lag = 0.0f64;
    while start.elapsed() < wall {
        let t = player.update();
        let at = player.frame_time(id).unwrap();
        if shown != Some(at) {
            // CT_TRACE=1 lists every frame shown.
            if std::env::var_os("CT_TRACE").is_some() {
                eprintln!(
                    "{:>6.3} s: clock {:>7.3} s, shows {:>7.3} s",
                    start.elapsed().as_secs_f64(),
                    clip.source_time(t).as_seconds(),
                    at.as_seconds()
                );
            }
            changes += 1;
            keyframes += i32::from(keys.contains(&at));
            shown = Some(at);
        }
        let behind = (clip.source_time(t) - at).as_seconds() / speed.factor();
        lag = lag.max(behind);
        std::thread::sleep(Duration::from_millis(16));
    }
    Measured {
        rate: changes as f64 / start.elapsed().as_secs_f64(),
        lag,
        keyframes: keyframes as f64 / changes.max(1) as f64,
    }
}

/// Acceptance: a 1080p30 recording at 4× shows at least 25 distinct frames per second.
/// `cargo test -p ct-engine --release --test speed_video -- --ignored --nocapture`
#[test]
#[ignore = "generates large media; measures the machine"]
fn a_1080p_recording_plays_smoothly_at_4x() {
    let path = recording("rec1080.mp4", "1920x1080", 20, "");
    for max_size in [(1280, 720), (1920, 1080)] {
        let measured = measure(
            &path,
            Speed::from_factor(4.0),
            Duration::from_secs(4),
            max_size,
        );
        eprintln!("1080p at 4× into {max_size:?}: {measured}");
        assert!(measured.rate >= 25.0);
    }
}

/// Acceptance: a 4K recording at 10× never falls more than 1 s behind the clock.
/// Also reports a stress case whose frames are far too heavy to decode them all
/// (noise: about 230 Mbit/s, a keyframe takes about 0.3 s; the file is deleted again).
#[test]
#[ignore = "generates large media; measures the machine"]
fn a_4k_recording_keeps_up_at_10x() {
    let path = recording("rec2160.mp4", "3840x2160", 45, "");
    for max_size in [(1280, 720), (1920, 1080)] {
        let measured = measure(&path, Speed::MAX, Duration::from_secs(4), max_size);
        eprintln!("4K at 10× into {max_size:?}: {measured}");
        assert!(measured.lag <= 1.0);
    }
    let noisy = recording(
        "rec2160-noise.mp4",
        "3840x2160",
        32,
        ",noise=alls=12:allf=t",
    );
    for max_size in [(1280, 720), (1920, 1080)] {
        let measured = measure(&noisy, Speed::MAX, Duration::from_secs(3), max_size);
        eprintln!("noisy 4K at 10× into {max_size:?}: {measured}");
    }
    let _ = std::fs::remove_file(noisy);
}
