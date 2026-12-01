//! The bundled sample project in `samples/getting-started/`.
//!
//! `generate_sample_project` (ignored) regenerates it: the media from FFmpeg test
//! sources only (a test pattern and three sine tones, no foreign material), the project
//! through the editor's own edits. Run it with the Windows FFmpeg SDK on PATH:
//!
//!   powershell -File tools/cargo.ps1 test -p ct-app --test sample_project -- --ignored
//!
//! `bundled_sample_project_opens` keeps the committed project loadable by every build.
#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;

use ct_app::EditorApp;
use ct_app::settings::Settings;
use ct_model::{Annotation, Clip, ClipSource, MediaItem, Project, Time};
use std::path::{Path, PathBuf};

const PROJECT: &str = "getting-started.ctproj";
const SCREEN: &str = "screen.mp4";
const MUSIC: &str = "music.m4a";

fn sample_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples/getting-started")
}

fn ffmpeg(output: &Path, args: &[&str]) {
    let status = std::process::Command::new(ffmpeg_tools::tool("ffmpeg"))
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(args)
        // Byte-stable output: no encoder strings, dates or thread-dependent slices.
        .args([
            "-map_metadata",
            "-1",
            "-fflags",
            "+bitexact",
            "-threads",
            "1",
        ])
        .arg(output)
        .status()
        .expect("FFmpeg must be on PATH (tools/cargo.ps1 adds the SDK)");
    assert!(status.success(), "generating {}", output.display());
}

fn secs(value: f64) -> Time {
    Time::from_seconds(value)
}

#[test]
#[ignore = "regenerates samples/getting-started; needs FFmpeg"]
fn generate_sample_project() {
    let dir = sample_dir();
    std::fs::create_dir_all(&dir).unwrap();
    let screen = dir.join(SCREEN);
    let music = dir.join(MUSIC);
    // A 16-second 1280x720 test pattern stands in for a screen recording.
    ffmpeg(
        &screen,
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=1280x720:rate=30:duration=16",
            "-c:v",
            "libx264",
            "-preset",
            "veryslow",
            "-crf",
            "32",
            "-g",
            "60",
            "-pix_fmt",
            "yuv420p",
            "-colorspace",
            "bt709",
            "-color_primaries",
            "bt709",
            "-color_trc",
            "bt709",
            "-color_range",
            "tv",
            "-flags:v",
            "+bitexact",
        ],
    );
    // A quiet A-major chord with fades as background music.
    ffmpeg(
        &music,
        &[
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=220:sample_rate=48000:duration=12",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=277.18:sample_rate=48000:duration=12",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=329.63:sample_rate=48000:duration=12",
            "-filter_complex",
            "[0][1][2]amix=inputs=3,volume=0.35,afade=t=in:d=1.5,afade=t=out:st=10:d=2,aformat=channel_layouts=stereo",
            "-c:a",
            "aac",
            "-b:a",
            "96k",
            "-flags:a",
            "+bitexact",
        ],
    );

    let ctx = egui::Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let screen_info = ct_media::probe(&screen).expect("probe screen");
    let music_info = ct_media::probe(&music).expect("probe music");
    let (screen_id, music_id) = app
        .edit("Sample media", |p| {
            p.settings.canvas = [1280, 720];
            let add = |p: &mut Project, path: &Path, info| {
                let id = p.new_media_id();
                p.media.push(MediaItem {
                    id,
                    path: path.to_owned(),
                    name: path.file_name().unwrap().to_string_lossy().into_owned(),
                    info,
                    cursor: None,
                    provenance: None,
                });
                id
            };
            let screen_id = add(p, &screen, screen_info);
            let music_id = add(p, &music, music_info);
            Ok((screen_id, music_id))
        })
        .expect("media");

    // Two parts of the recording with the middle cut out: 0-6 s and 9-15 s.
    app.edit("Sample cut", |p| {
        let source = |audio| ClipSource::Media {
            media: screen_id,
            video_stream: Some(0),
            audio_stream: audio,
        };
        let first = Clip::new(
            secs(0.0),
            secs(6.0),
            source(None),
            secs(0.0),
            Some(secs(16.0)),
        );
        let second = Clip::new(
            secs(6.0),
            secs(6.0),
            source(None),
            secs(9.0),
            Some(secs(16.0)),
        );
        p.timeline.insert_clip(0, first)?;
        p.timeline.insert_clip(0, second)?;
        let music = Clip::new(
            secs(0.0),
            secs(12.0),
            ClipSource::Media {
                media: music_id,
                video_stream: None,
                audio_stream: Some(0),
            },
            secs(0.0),
            Some(secs(12.0)),
        );
        p.timeline.insert_clip(1, music)?;
        Ok(())
    })
    .expect("cut");

    app.add_annotation(Annotation::text("Getting started"), None, secs(0.0))
        .expect("title");
    app.edit("Sample captions and chapters", |p| {
        let captions = &mut p.timeline.captions;
        captions.add(
            secs(0.5),
            secs(3.5),
            "Press S to split a clip at the playhead.".into(),
        );
        captions.add(
            secs(4.0),
            secs(7.5),
            "The middle of this recording was cut out.".into(),
        );
        captions.add(
            secs(8.0),
            secs(11.5),
            "Press Ctrl+E to export the video.".into(),
        );
        p.timeline.add_marker(secs(0.0), "Introduction");
        p.timeline.add_marker(secs(6.0), "After the cut");
        Ok(())
    })
    .expect("captions");

    app.project().save(&dir.join(PROJECT)).expect("save");
    // The saved project names its media relative to itself and opens again.
    bundled_sample_project_opens();
}

#[test]
fn bundled_sample_project_opens() {
    let dir = sample_dir();
    let project = Project::load(&dir.join(PROJECT)).expect("the bundled sample project loads");
    let text = std::fs::read_to_string(dir.join(PROJECT)).unwrap();
    for name in [SCREEN, MUSIC] {
        assert!(dir.join(name).is_file(), "{name} is bundled");
        assert!(
            text.contains(&format!("\"{name}\"")),
            "{name} is stored relative to the project, so the folder can move"
        );
    }
    assert!(project.missing_media().is_empty());
    assert_eq!(project.media.len(), 2);
    assert_eq!(project.timeline.captions.cues.len(), 3);
    assert_eq!(project.timeline.markers.len(), 2);
    assert_eq!(project.timeline.end(), secs(12.0));
}
