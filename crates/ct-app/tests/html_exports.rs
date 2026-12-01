//! Real generated media checks the HTML delivery, separate from its fake-renderer tests.
use ct_app::{export_presets, html_export};
use ct_i18n::Language;
use ct_media::VideoDecoder;
use std::{path::Path, process::Command, sync::atomic::AtomicBool};

#[path = "html_exports/captions.rs"]
mod captions;
#[path = "html_exports/cli.rs"]
mod cli;
#[path = "html_exports/cli_range.rs"]
mod cli_range;
#[path = "html_exports/fixture.rs"]
mod fixture;
use fixture::*;
#[path = "../../../tools/test_support/failure_artifacts.rs"]
mod failure_artifacts;
#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;

/// The compared videos are two separate libx264 encodes of the same timeline.
/// Under parallel test load they were seen to differ in macroblocks of the fading
/// caption box (up to 20 levels, at most 0.26 levels on average over the picture);
/// serial runs match exactly. Differences of that kind are allowed. Showing the
/// neighbouring frame instead differs by at least 2.2 levels on average wherever the
/// picture changes, so a wrong or shifted frame still fails, and clocks and frame
/// counts stay exact.
fn assert_same_picture(actual: &[u8], expected: &[u8], what: &str) {
    assert_eq!(actual.len(), expected.len(), "{what}: picture size");
    let differences = actual.iter().zip(expected).map(|(a, b)| a.abs_diff(*b));
    let worst = differences.clone().max().unwrap_or(0);
    let mean = differences.map(f64::from).sum::<f64>() / actual.len().max(1) as f64;
    assert!(
        worst <= 40 && mean <= 0.75,
        "{what}: decoded pictures differ by up to {worst} levels, {mean:.3} on average"
    );
}

#[test]
fn html_zip_keeps_exact_chapter_clocks_and_matches_ordinary_decoded_video() {
    let directory = failure_artifacts::FailureArtifacts::new("cinetake-html-parity-");
    let project = project();
    let before = project.clone();
    let options = options();
    let path = directory.path().join("delivery.zip");
    let job =
        html_export::build_job(&project, &options, path.clone(), TITLE, Language::English).unwrap();
    let mut rendered = false;
    let mut packaged = false;
    let mut published = false;
    html_export::export_new_file(&project, &job, &AtomicBool::new(false), |progress| {
        assert!(
            !path.exists(),
            "only completed archives may appear at the destination"
        );
        match progress {
            html_export::Progress::Rendering(_) => rendered = true,
            html_export::Progress::Packaging {
                completed_bytes,
                total_bytes,
            } => {
                assert!(rendered);
                assert!(completed_bytes <= total_bytes);
                packaged = true;
            }
            html_export::Progress::Publishing => {
                assert!(packaged);
                published = true;
            }
        }
    })
    .unwrap();
    assert!(rendered && packaged && published);
    assert_eq!(project, before);
    let contents = extract(&path, directory.path());
    let html = std::str::from_utf8(&contents["index.html"]).unwrap();
    assert!(html.contains("data-start=\"0.5\" data-end=\"1.5\""));
    assert!(html.contains("data-start=\"1.5\" data-end=\"2.5\""));
    assert!(html.contains("data-start=\"2.5\" data-end=\"3\""));
    assert_eq!(html.matches("data-start=").count(), 3);
    assert!(html.contains("Root &amp; child · Child Б"));
    assert!(html.contains("&lt;/script&gt;&lt;img src=x onerror=alert(1)&gt;"));
    assert!(!html.contains("<img"));
    assert!(!html.contains("Trimmed child point"));
    assert!(!html.contains("At exclusive end"));
    assert!(html.contains("Chapter 3"));
    assert!(html.contains("<html lang=\"en\""));
    assert!(!html.contains(directory.path().to_str().unwrap()));

    let ordinary_path = directory.path().join("ordinary.mp4");
    let ordinary_job =
        export_presets::build_job(&project, &options, ordinary_path.clone()).unwrap();
    export_presets::export_new_file(&project, &ordinary_job, &AtomicBool::new(false), |_| {})
        .unwrap();
    let actual_path = directory.path().join("video.mp4");
    let info = ct_media::probe(&actual_path).unwrap();
    assert_eq!(info.video.len(), 1);
    assert!(info.audio.is_empty());
    let mut actual = VideoDecoder::open(&actual_path, None).unwrap();
    let mut ordinary = VideoDecoder::open(&ordinary_path, None).unwrap();
    let mut count = 0;
    let mut first = None;
    let mut varied = false;
    while let Some(frame) = actual.next_frame().unwrap() {
        let reference = ordinary
            .next_frame()
            .unwrap()
            .expect("same number of ordinary frames");
        assert_eq!([frame.width, frame.height], [96, 64]);
        assert_eq!(frame.pts, reference.pts);
        assert_same_picture(
            &frame.rgba,
            &reference.rgba,
            &format!("decoded export frame {count}"),
        );
        if let Some(pixels) = &first {
            varied |= pixels != &frame.rgba;
        } else {
            first = Some(frame.rgba);
        }
        count += 1;
    }
    assert_eq!(
        count, 36,
        "three seconds at output 12 fps, independent of project FPS"
    );
    assert!(ordinary.next_frame().unwrap().is_none());
    assert!(varied, "the retimed group and animated cue are exercised");
    drop((actual, ordinary));
    directory.close().unwrap();
}

fn chapters(path: &Path) -> serde_json::Value {
    let output = Command::new(ffmpeg_tools::tool("ffprobe"))
        .args(["-v", "error", "-show_chapters", "-of", "json"])
        .arg(path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn html_toc_off_removes_navigation_and_actual_native_chapters() {
    let directory = tempfile::tempdir().unwrap();
    let p = project();
    let mut options = options();
    options.chapters = false;
    let path = directory.path().join("without-toc.zip");
    let job = html_export::build_job(&p, &options, path.clone(), TITLE, Language::German).unwrap();
    html_export::export_new_file(&p, &job, &AtomicBool::new(false), |_| {}).unwrap();
    let contents = extract(&path, directory.path());
    let html = std::str::from_utf8(&contents["index.html"]).unwrap();
    assert!(html.contains("<html lang=\"de\""));
    assert!(!html.contains("<nav"));
    assert!(!html.contains("data-start"));
    assert!(
        chapters(&directory.path().join("video.mp4"))["chapters"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    directory.close().unwrap();
}

#[test]
#[ignore = "Generates retained, owned EN/DE/RU artifacts for explicit headless browser acceptance"]
fn generate_html_browser_fixtures() {
    let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    let directory = tempfile::Builder::new()
        .prefix("html-browser-generated-")
        .tempdir_in(target)
        .unwrap();
    project()
        .save(&directory.path().join("generated.ctproj"))
        .unwrap();
    for (language, code, fallback) in [
        (Language::English, "en", "Chapter 3"),
        (Language::German, "de", "Kapitel 3"),
        (Language::Russian, "ru", "Глава 3"),
    ] {
        let child = directory.path().join(code);
        export_fixture(&child, language);
        let manifest = serde_json::json!({
            "fixture": "generated-html-acceptance-v1",
            "title": TITLE, "language": code, "duration": 3,
            "starts": [0.5, 1.5, 2.5], "ends": [1.5, 2.5, 3.0],
            "labels": [FIRST, SECOND, fallback]
        });
        std::fs::write(
            child.join(".generated-acceptance.json"),
            serde_json::to_vec_pretty(&manifest).unwrap(),
        )
        .unwrap();
    }
    let retained = directory.keep();
    println!("HTML_BROWSER_FIXTURES={}", retained.display());
}
