//! A recording placed as one clip per source (SPEC R11) sounds exactly like the earlier
//! placement that played the system audio inside the screen clip: no part is offset by
//! a sample, also after a speed change that the source-clock link carries to every part.

#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ct_app::recording_placement::{RecordingLabels, place};
use ct_app::ui::speed::with_partners;
use ct_engine::mixer::OfflineMixer;
use ct_model::media::stream_title;
use ct_model::{Clip, ClipId, ClipSource, FrameRate, MediaId, MediaItem, Project, Speed, Time};

const RATE: u32 = 48_000;

/// A screen recording as the recorder writes it: a picture, a loud microphone and quieter
/// system audio at different pitches, each stream titled with its role.
fn recording() -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("recording-placement");
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("four-roles.mkv");
    if !out.exists() {
        // Write privately and move into place, so no test opens a half-written file.
        let tmp = dir.join(format!("tmp-{}-four-roles.mkv", std::process::id()));
        let status = std::process::Command::new(ffmpeg_tools::tool("ffmpeg"))
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args([
                "-f",
                "lavfi",
                "-i",
                "testsrc2=s=320x180:r=30:d=3",
                "-f",
                "lavfi",
                "-i",
                // FFmpeg's sine has an amplitude of 1/8: 0.5 and 0.2.
                "sine=frequency=440:sample_rate=48000:duration=3,volume=4",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=1000:sample_rate=48000:duration=3,volume=1.6",
                "-map",
                "0:v",
                "-map",
                "1:a",
                "-map",
                "2:a",
                "-c:v",
                "ffv1",
                "-c:a",
                "pcm_s16le",
                "-metadata:s:v:0",
                &format!("title={}", stream_title::SCREEN),
                "-metadata:s:a:0",
                &format!("title={}", stream_title::MICROPHONE),
                "-metadata:s:a:1",
                &format!("title={}", stream_title::SYSTEM_AUDIO),
            ])
            .arg(&tmp)
            .status()
            .unwrap();
        assert!(status.success());
        if std::fs::rename(&tmp, &out).is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
    }
    out
}

fn project_with_recording() -> (Project, MediaItem) {
    let path = recording();
    let item = MediaItem {
        id: MediaId(1),
        name: "four-roles.mkv".into(),
        info: ct_media::probe(&path).unwrap(),
        path,
        cursor: None,
        provenance: None,
    };
    let mut project = Project::default();
    project.media.push(item.clone());
    (project, item)
}

fn audio_index(item: &MediaItem, title: &str) -> usize {
    item.info
        .audio
        .iter()
        .find(|stream| stream.title.as_deref() == Some(title))
        .unwrap()
        .index
}

/// The placement before R11: the screen picture with the system audio in one clip, the
/// microphone on the track above, linked to the same source clock.
fn combined(item: &MediaItem) -> (Project, ClipId) {
    let (mut project, _) = project_with_recording();
    let link = Some(project.timeline.new_link_id());
    let clip = |video_stream, audio_stream| Clip {
        link,
        ..Clip::new(
            Time::ZERO,
            item.info.duration,
            ClipSource::Media {
                media: item.id,
                video_stream,
                audio_stream,
            },
            Time::ZERO,
            Some(item.info.duration),
        )
    };
    let system = audio_index(item, stream_title::SYSTEM_AUDIO);
    let microphone = audio_index(item, stream_title::MICROPHONE);
    let screen = project
        .timeline
        .insert_clip(0, clip(Some(item.info.video[0].index), Some(system)))
        .unwrap();
    project
        .timeline
        .insert_clip(1, clip(None, Some(microphone)))
        .unwrap();
    (project, screen)
}

fn labels() -> RecordingLabels {
    RecordingLabels {
        screen: "Screen".into(),
        microphone: "Microphone".into(),
        system_audio: "System audio".into(),
        camera: "Camera".into(),
        audio: "Audio".into(),
    }
}

/// The placement since R11: one clip per source.
fn split() -> (Project, Vec<ClipId>) {
    let (mut project, _) = project_with_recording();
    let placed = place(&mut project, MediaId(1), None, &[], &labels()).unwrap();
    (project, placed.clips)
}

/// Where a clip starts and ends, in seconds.
fn span(project: &Project, id: ClipId) -> (f64, f64) {
    let clip = project.timeline.clip(id).unwrap();
    (clip.start.as_seconds(), clip.end().as_seconds())
}

fn s(seconds: f64) -> Time {
    Time::from_seconds(seconds)
}

/// The interleaved stereo samples from `from` to `to` seconds.
fn between(samples: &[f32], from: f64, to: f64) -> &[f32] {
    let index = |t: f64| (t * RATE as f64).round() as usize * 2;
    &samples[index(from)..index(to)]
}

fn mix(project: &Project, seconds: f64) -> Vec<f32> {
    let mut mixer = OfflineMixer::new(Arc::new(project.clone()), RATE);
    let frames = (seconds * RATE as f64).round() as usize;
    let mut out = vec![0.0f32; frames * 2];
    // Uneven chunks, as a device asks for them.
    let mut done = 0;
    while done < frames {
        let count = 997.min(frames - done);
        mixer.render(
            Time::from_samples(done as i64, RATE),
            &mut out[done * 2..(done + count) * 2],
        );
        done += count;
    }
    out
}

fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len().max(1) as f32).sqrt()
}

fn assert_same_sound(a: &[f32], b: &[f32]) {
    assert_eq!(a.len(), b.len());
    let worst = a
        .iter()
        .zip(b)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0f32, f32::max);
    assert!(worst <= 1e-6, "largest sample difference {worst}");
}

#[test]
fn separate_parts_mix_exactly_like_the_combined_recording() {
    let (_, item) = project_with_recording();
    assert_eq!(item.info.audio.len(), 2);
    let (before, _) = combined(&item);
    let (after, parts) = split();
    assert_eq!(parts.len(), 3, "screen, microphone and system audio");
    let reference = mix(&before, 3.5);
    let placed = mix(&after, 3.5);
    // Both sounds play: the sum of a 0.5 and a 0.2 sine has an RMS of about 0.38.
    let level = rms(&reference[RATE as usize * 2 / 2..RATE as usize * 2 * 5 / 2]);
    assert!((0.3..0.45).contains(&level), "RMS {level}");
    assert_same_sound(&reference, &placed);
    // Silence after the recording, in both.
    assert!(rms(&placed[RATE as usize * 2 * 3 + 4_000..]) < 1e-4);
}

#[test]
fn a_speed_change_of_one_part_keeps_every_sound_in_sync() {
    let (_, item) = project_with_recording();
    let (mut before, screen) = combined(&item);
    let group = with_partners(&before.timeline, &[screen]);
    assert_eq!(group.len(), 2, "the screen and its microphone");
    before
        .timeline
        .set_speed(&group, Speed::from_factor(2.0), Some(FrameRate::FPS_30))
        .unwrap();
    let (mut after, parts) = split();
    // Selected alone, the system audio takes the screen and the microphone along.
    let group = with_partners(&after.timeline, &[parts[2]]);
    assert_eq!(group.len(), 3);
    after
        .timeline
        .set_speed(&group, Speed::from_factor(2.0), Some(FrameRate::FPS_30))
        .unwrap();
    let screen = after.timeline.clip(parts[0]).unwrap().clone();
    assert_eq!(screen.speed, Speed::from_factor(2.0));
    for id in &parts {
        let clip = after.timeline.clip(*id).unwrap();
        assert_eq!(
            (clip.start, clip.source_in, clip.duration, clip.speed),
            (
                screen.start,
                screen.source_in,
                screen.duration,
                screen.speed
            )
        );
    }
    let reference = mix(&before, 2.0);
    assert!(rms(&reference[..RATE as usize * 2]) > 0.3);
    assert_same_sound(&reference, &mix(&after, 2.0));
}

/// One edit of the screen picture alone, as a click selects it.
type Edit = fn(&mut ct_model::Timeline, ClipId);

#[test]
fn cutting_moving_or_trimming_the_screen_takes_its_sounds_along() {
    let (_, item) = project_with_recording();
    let edits: [(&str, Edit); 4] = [
        ("cut, then delete the right half", |timeline, screen| {
            let right = timeline.split(&[screen], s(1.5)).unwrap();
            timeline.delete_clips(&right[..1]).unwrap();
        }),
        ("move", |timeline, screen| {
            timeline.move_clips(&[screen], s(4.0), 0).unwrap();
        }),
        ("trim the end", |timeline, screen| {
            timeline.trim_end(screen, s(2.0)).unwrap();
        }),
        ("trim the start", |timeline, screen| {
            timeline.trim_start(screen, s(1.0)).unwrap();
        }),
    ];
    for (edit, apply) in edits {
        // Before R11 the system audio was in the screen clip: it went along.
        let (mut before, screen) = combined(&item);
        apply(&mut before.timeline, screen);
        let (mut after, parts) = split();
        apply(&mut after.timeline, parts[0]);
        for id in &parts[1..] {
            assert_eq!(span(&after, *id), span(&after, parts[0]), "{edit}");
        }
        assert_same_sound(&mix(&before, 7.5), &mix(&after, 7.5));
    }
}

#[test]
fn ripple_deleting_part_of_one_recording_keeps_the_next_one_in_sync() {
    let (single, _) = split();
    let reference = mix(&single, 3.0);
    let (mut project, _) = project_with_recording();
    let first = place(&mut project, MediaId(1), None, &[], &labels()).unwrap();
    let second = place(&mut project, MediaId(1), None, &[], &labels()).unwrap();
    assert_eq!(span(&project, second.screen), (3.0, 6.0));
    // Cut the first screen at 1 s and ripple its head away.
    project.timeline.split(&[first.screen], s(1.0)).unwrap();
    project
        .timeline
        .ripple_delete_clips(&[first.screen])
        .unwrap();
    for id in &second.clips {
        assert_eq!(span(&project, *id), (2.0, 5.0));
    }
    let mixed = mix(&project, 5.0);
    assert_same_sound(between(&mixed, 2.0, 5.0), &reference);
}

#[test]
fn packing_a_magnetic_lowest_track_keeps_later_recordings_in_sync() {
    let (single, _) = split();
    let reference = mix(&single, 3.0);
    let (mut project, _) = project_with_recording();
    let first = place(&mut project, MediaId(1), None, &[], &labels()).unwrap();
    project.timeline.set_magnetic(0, true).unwrap();
    let second = place(&mut project, MediaId(1), None, &[], &labels()).unwrap();
    // Cut the first screen at 1 s and delete its right half: packing pulls the next
    // screen back by 2 s, and its sounds come along.
    let right = project.timeline.split(&[first.screen], s(1.0)).unwrap();
    project.timeline.delete_clips(&right[..1]).unwrap();
    for id in &second.clips {
        assert_eq!(span(&project, *id), (1.0, 4.0));
    }
    let mixed = mix(&project, 4.0);
    assert_same_sound(between(&mixed, 1.0, 4.0), &reference);
}
