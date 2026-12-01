use super::*;
use ct_app::{
    batch_export::{self, Item, Outcome},
    export_delivery::Delivery,
    export_presets::ExportOptions,
    html_export,
};
use ct_engine::captions::CaptionExport;
use ct_i18n::Language;
use ct_media::{MediaWriter, VideoSettings};
use std::{collections::BTreeMap, fs, io::Read, path::PathBuf, process::Command};

fn options(range: Option<(Time, Time)>, fps: u32) -> ExportOptions {
    let mut options = ExportOptions {
        hardware: false,
        exact_size: Some(SIZE),
        frame_rate: Some(FrameRate::new(fps, 1)),
        range,
        fast_start: true,
        captions: CaptionExport::Soft,
        ..Default::default()
    };
    options.customize();
    options.custom.audio = None;
    options.custom.rate = Some(RateControl::Quality(0));
    options
}

fn extract(path: &Path, destination: &Path) -> BTreeMap<String, Vec<u8>> {
    fs::create_dir(destination).unwrap();
    let mut archive = zip::ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
    assert_eq!(archive.len(), 4);
    let mut contents = BTreeMap::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let name = entry.name().unwrap().into_owned();
        assert!(["index.html", "player.css", "player.js", "video.mp4"].contains(&name.as_str()));
        assert!(entry.size() < 2 * 1024 * 1024);
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        fs::write(destination.join(&name), &bytes).unwrap();
        assert!(contents.insert(name, bytes).is_none());
    }
    contents
}

/// Codec-only reference: author the literal raster directly into the exact
/// software video settings. No project renderer participates in this oracle.
fn h264_reference(path: &Path, fps: u32, pictures: &[Vec<u8>]) -> Vec<ct_media::VideoFrame> {
    let video = VideoSettings {
        encoder: "libx264".into(),
        width: SIZE[0],
        height: SIZE[1],
        frame_rate: FrameRate::new(fps, 1),
        rate: RateControl::Quality(0),
        preset: Some("medium".into()),
        keyframe_interval: Some(fps * 2),
    };
    let mut writer = MediaWriter::create(path, Some(&video), None, &[]).unwrap();
    for picture in pictures {
        writer.write_video(picture, SIZE[0], SIZE[1]).unwrap();
    }
    writer.finish().unwrap();
    decoded(path)
}

fn same_video(actual: &Path, reference: &[ct_media::VideoFrame]) {
    let frames = decoded(actual);
    assert_eq!(frames.len(), reference.len());
    for (index, (actual, expected)) in frames.iter().zip(reference).enumerate() {
        assert_eq!(actual.pts, expected.pts, "frame{index} presentation clock");
        same(
            &actual.rgba,
            &expected.rgba,
            "published H264 matches independently encoded literal occupancy",
        );
    }
}

#[test]
fn html_and_mixed_batch_publish_actual_motion_video_without_changing_saved_projects() {
    let directory = tempfile::tempdir().unwrap();
    let mut color = color_project();
    color
        .timeline
        .captions
        .add(ms(1000), ms(1200), "literal & <center>".into());
    let before = color.clone();
    let color_options = options(Some((ms(1000), ms(1200))), 10);
    let reference = h264_reference(
        &directory.path().join("literal.mp4"),
        10,
        &[expected(0, [28, 0, 0]), expected(12, [28, 0, 0])],
    );
    let html_path = directory.path().join("individual.zip");
    let html_job = html_export::build_job(
        &color,
        &color_options,
        html_path.clone(),
        "Motion center",
        Language::English,
    )
    .unwrap();
    let mut packaging = false;
    let mut publishing = false;
    html_export::export_new_file(&color, &html_job, &AtomicBool::new(false), |progress| {
        assert!(
            !html_path.exists(),
            "destination stays absent until publication"
        );
        match progress {
            html_export::Progress::Packaging { .. } => packaging = true,
            html_export::Progress::Publishing => {
                assert!(packaging);
                publishing = true;
            }
            html_export::Progress::Rendering(_) => {}
        }
    })
    .unwrap();
    assert!(packaging && publishing);
    let html_directory = directory.path().join("individual");
    let contents = extract(&html_path, &html_directory);
    let html = std::str::from_utf8(&contents["index.html"]).unwrap();
    assert!(html.contains("data-start=\"0\" data-end=\"0.2\""));
    assert!(html.contains("Motion &lt;center&gt;"));
    assert!(html.contains("literal &amp; &lt;center&gt;"));
    same_video(&html_directory.join("video.mp4"), &reference);
    let protected = fs::read(&html_path).unwrap();
    assert!(
        html_export::export_new_file(&color, &html_job, &AtomicBool::new(false), |_| {}).is_err()
    );
    assert_eq!(fs::read(&html_path).unwrap(), protected);
    assert_eq!(color, before);

    let nested = nested_group_project();
    let source_a = directory.path().join("color.ctproj");
    let source_b = directory.path().join("nested.ctproj");
    color.save(&source_a).unwrap();
    nested.save(&source_b).unwrap();
    let original_a = fs::read(&source_a).unwrap();
    let original_b = fs::read(&source_b).unwrap();
    let items = [
        Item {
            delivery: Delivery::File,
            project: source_a.clone(),
            output: directory.path().join("batch-file.mp4"),
            options: color_options,
        },
        Item {
            delivery: Delivery::Html5,
            project: source_b.clone(),
            output: directory.path().join("batch-html.zip"),
            options: options(Some((ms(2250), ms(2350))), 20),
        },
    ];
    let mut html_packaging = false;
    let mut html_publishing = false;
    assert_eq!(
        batch_export::run_in_language(&items, Language::German, &AtomicBool::new(false), |event| {
            if let batch_export::Event::Progress { index: 1, progress } = event {
                match progress {
                    html_export::Progress::Packaging { .. } => html_packaging = true,
                    html_export::Progress::Publishing => {
                        assert!(html_packaging);
                        html_publishing = true;
                    }
                    html_export::Progress::Rendering(_) => {}
                }
            }
        }),
        vec![Outcome::Completed, Outcome::Completed]
    );
    assert!(html_packaging && html_publishing);
    same_video(&items[0].output, &reference);
    let nested_reference = h264_reference(
        &directory.path().join("nested-literal.mp4"),
        20,
        &[expected(0, [28, 0, 0]), expected(12, [0, 0, 28])],
    );
    let nested_directory = directory.path().join("batch-html");
    let nested_contents = extract(&items[1].output, &nested_directory);
    assert!(
        std::str::from_utf8(&nested_contents["index.html"])
            .unwrap()
            .contains("<html lang=\"de\"")
    );
    same_video(&nested_directory.join("video.mp4"), &nested_reference);
    let protected_rows: Vec<_> = items
        .iter()
        .map(|item| fs::read(&item.output).unwrap())
        .collect();
    let rejected =
        batch_export::run_in_language(&items, Language::German, &AtomicBool::new(false), |_| {});
    assert!(
        rejected
            .iter()
            .all(|outcome| matches!(outcome, Outcome::Failed(_)))
    );
    for (item, protected) in items.iter().zip(protected_rows) {
        assert_eq!(fs::read(&item.output).unwrap(), protected);
    }
    assert_eq!(fs::read(&source_a).unwrap(), original_a);
    assert_eq!(fs::read(&source_b).unwrap(), original_b);
    assert_eq!(color, before);
    directory.close().unwrap();
}

fn cli(project: &Path, output: &Path, delivery: &str) -> std::process::Output {
    // Explicit test-only override lets the exact same checks accept a fresh
    // portable console executable; absence always uses Cargo's compiled binary.
    let executable = std::env::var_os("CT_MOTION_TEST_CLI")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_cinetake-cli")));
    Command::new(executable)
        .current_dir(project.parent().unwrap())
        .arg("export")
        .arg(project)
        .arg(output)
        .args([
            "--delivery",
            delivery,
            "--software",
            "--audio",
            "none",
            "--captions",
            "soft",
            "--resolution",
            "144x72",
            "--fps",
            "10",
            "--rate",
            "crf",
            "--crf",
            "0",
        ])
        .output()
        .unwrap()
}

#[test]
fn actual_cli_file_and_html_decode_motion_and_protect_source_and_destinations() {
    let directory = tempfile::tempdir().unwrap();
    let project = color_project();
    let source = directory.path().join("generated-motion.ctproj");
    project.save(&source).unwrap();
    let source_bytes = fs::read(&source).unwrap();
    let reference = h264_reference(
        &directory.path().join("literal.mp4"),
        10,
        &[expected(0, [28, 0, 0]), expected(12, [28, 0, 0])],
    );
    for (delivery, name) in [("file", "cli.mp4"), ("html", "cli.zip")] {
        let path = directory.path().join(name);
        let output = cli(&source, &path, delivery);
        assert!(
            output.status.success(),
            "stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let video = if delivery == "html" {
            let destination = directory.path().join("unpacked");
            let contents = extract(&path, &destination);
            let html = std::str::from_utf8(&contents["index.html"]).unwrap();
            assert!(html.contains("data-start=\"1\" data-end=\"2.5\""));
            assert!(html.contains("Motion &lt;center&gt;"));
            destination.join("video.mp4")
        } else {
            path.clone()
        };
        let frames = decoded(&video);
        assert_eq!(
            frames.len(),
            25,
            "whole2500ms timeline at10fps, independent of project30000/1001"
        );
        for (index, expected) in reference.iter().enumerate() {
            let frame = &frames[index + 10];
            assert_eq!(frame.pts, ms(1000 + index as i64 * 100));
            same(
                &frame.rgba,
                &expected.rgba,
                "actual CLI motion occupancy at absolute1.0/1.1s",
            );
        }
        let protected = fs::read(&path).unwrap();
        let collision = cli(&source, &path, delivery);
        assert_eq!(collision.status.code(), Some(2));
        assert_eq!(fs::read(&path).unwrap(), protected);
        assert_eq!(fs::read(&source).unwrap(), source_bytes);
    }
    directory.close().unwrap();
}

#[test]
#[ignore = "Retains generated motion HTML/video assets for explicit browser and portable acceptance"]
fn generate_motion_html_acceptance_fixture() {
    let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    let directory = tempfile::Builder::new()
        .prefix("motion-html-generated-")
        .tempdir_in(target)
        .unwrap();
    let mut project = color_project();
    project
        .timeline
        .captions
        .add(ms(1000), ms(1200), "Motion <center> & captions".into());
    project
        .save(&directory.path().join("generated-motion.ctproj"))
        .unwrap();
    let output = directory.path().join("motion.zip");
    let job = html_export::build_job(
        &project,
        &options(Some((ms(1000), ms(1200))), 10),
        output.clone(),
        "Transform motion blur",
        Language::English,
    )
    .unwrap();
    html_export::export_new_file(&project, &job, &AtomicBool::new(false), |_| {}).unwrap();
    let assets = directory.path().join("player");
    extract(&output, &assets);
    let reference = h264_reference(
        &directory.path().join("literal.mp4"),
        10,
        &[expected(0, [28, 0, 0]), expected(12, [28, 0, 0])],
    );
    same_video(&assets.join("video.mp4"), &reference);
    fs::write(directory.path().join("acceptance.json"), serde_json::to_vec_pretty(&serde_json::json!({
        "fixture": "generated-motion-html-v1", "size": SIZE, "fps": 10,
        "range_ms": [1000, 1200], "root_frame_times_ms": [1000, 1100], "output_frame_times_ms": [0, 100],
        "rect_centers_x_frame0": [24,36,48,60,72,84,96,108,120], "rect_size": [8,4],
        "rows": [34,38], "rgb_before_codec": [28,0,0], "frame1_shift_x": 12,
        "native_video_verified_against_independent_literal_codec_reference": true,
        "caption_text": "Motion <center> & captions"
    })).unwrap()).unwrap();
    println!("MOTION_HTML_FIXTURE={}", directory.keep().display());
}
