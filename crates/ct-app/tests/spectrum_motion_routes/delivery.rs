use super::*;
use ct_app::{
    batch_export::{self, Item, Outcome},
    export_delivery::Delivery,
    export_presets::ExportOptions,
    html_export,
};
use ct_engine::captions::CaptionExport;
use ct_i18n::Language;
use ct_media::{MediaWriter, RateControl, VideoDecoder, VideoSettings};
use ct_model::FrameRate;
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::AtomicBool,
};

fn captioned(mut project: Project) -> Project {
    project
        .timeline
        .captions
        .add(ms(1000), ms(1100), "Eight <sixteen> & thirty-two".into());
    project
}

fn options() -> ExportOptions {
    let mut options = ExportOptions {
        hardware: false,
        exact_size: Some(SIZE),
        frame_rate: Some(FrameRate::new(20, 1)),
        range: Some((ms(1000), ms(1100))),
        fast_start: true,
        captions: CaptionExport::Soft,
        ..Default::default()
    };
    options.customize();
    options.custom.audio = None;
    options.custom.rate = Some(RateControl::Quality(0));
    options
}

fn decoded(path: &Path) -> Vec<ct_media::VideoFrame> {
    let mut decoder = VideoDecoder::open(path, None).unwrap();
    let mut frames = Vec::new();
    while let Some(frame) = decoder.next_frame().unwrap() {
        assert_eq!([frame.width, frame.height], SIZE);
        frames.push(frame);
    }
    frames
}

fn extract(path: &Path, destination: &Path) -> BTreeMap<String, Vec<u8>> {
    fs::create_dir(destination).unwrap();
    let mut zip = zip::ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
    assert_eq!(zip.len(), 4);
    let mut contents = BTreeMap::new();
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).unwrap();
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

/// Full-frame route reference uses the shared frame renderer, but literal row
/// occupancy above independently rejects missing/wrong band geometry or exposure.
/// Encoding those checked rasters directly avoids an invented H264 pixel tolerance.
fn reference(
    project: &Project,
    bands: SpectrumBandCount,
    path: &Path,
) -> Vec<ct_media::VideoFrame> {
    // Soft captions remain in the descriptive export job but not in its video.
    let mut video_project = project.clone();
    video_project.timeline.captions = Default::default();
    let gpu = ct_render::headless_device().unwrap();
    let settings = VideoSettings {
        encoder: "libx264".into(),
        width: SIZE[0],
        height: SIZE[1],
        frame_rate: FrameRate::new(20, 1),
        rate: RateControl::Quality(0),
        preset: Some("medium".into()),
        keyframe_interval: Some(40),
    };
    let mut writer = MediaWriter::create(path, Some(&settings), None, &[]).unwrap();
    for (at, shift) in [(ms(1000), 0), (ms(1050), 2)] {
        let pixels = render_frame(&video_project, at, SIZE, Some(&gpu)).unwrap();
        assert_row(&pixels, bands, shift, true);
        writer.write_video(&pixels, SIZE[0], SIZE[1]).unwrap();
    }
    writer.finish().unwrap();
    decoded(path)
}

fn same_video(path: &Path, reference: &[ct_media::VideoFrame]) {
    let frames = decoded(path);
    assert_eq!(frames.len(), 2);
    assert_eq!(reference.len(), 2);
    for (index, (actual, expected)) in frames.iter().zip(reference).enumerate() {
        assert_eq!(actual.pts, ms(index as i64 * 50));
        assert_eq!(actual.pts, expected.pts);
        assert_eq!(
            actual.rgba, expected.rgba,
            "published raster matches checked direct frame {index}"
        );
    }
}

#[test]
fn individual_html_and_mixed_queue_keep_grouped_spectrum_motion_and_saved_bytes() {
    let fixture = Fixture::new();
    let audio_bytes = fs::read(&fixture.path).unwrap();
    let directory = FailureArtifacts::new("cinetake-spectrum-delivery-");
    let mut sources = Vec::new();
    let mut references = Vec::new();
    for bands in SpectrumBandCount::ALL {
        let project = captioned(fixture.project(bands));
        let before = project.clone();
        let source = directory
            .path()
            .join(format!("source-{}.ctproj", bands.count()));
        project.save(&source).unwrap();
        let source_bytes = fs::read(&source).unwrap();
        let reference = reference(
            &project,
            bands,
            &directory
                .path()
                .join(format!("reference-{}.mp4", bands.count())),
        );
        let path = directory
            .path()
            .join(format!("individual-{}.zip", bands.count()));
        let job = html_export::build_job(
            &project,
            &options(),
            path.clone(),
            "Spectrum motion",
            Language::English,
        )
        .unwrap();
        let mut packaging = false;
        let mut publishing = false;
        html_export::export_new_file(&project, &job, &AtomicBool::new(false), |progress| {
            assert!(!path.exists(), "no early publication");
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
        let extracted = directory
            .path()
            .join(format!("individual-{}", bands.count()));
        let contents = extract(&path, &extracted);
        let html = std::str::from_utf8(&contents["index.html"]).unwrap();
        assert!(html.contains("data-start=\"0\" data-end=\"0.1\""));
        assert!(html.contains("Spectrum &amp; motion"));
        assert!(html.contains("Eight &lt;sixteen&gt; &amp; thirty-two"));
        same_video(&extracted.join("video.mp4"), &reference);
        let protected = fs::read(&path).unwrap();
        assert!(
            html_export::export_new_file(&project, &job, &AtomicBool::new(false), |_| {}).is_err()
        );
        assert_eq!(fs::read(&path).unwrap(), protected);
        assert_eq!(project, before);
        assert_eq!(fs::read(&source).unwrap(), source_bytes);
        sources.push((source, source_bytes));
        references.push((bands, reference));
    }
    let at = |bands| {
        references
            .iter()
            .position(|(candidate, _)| *candidate == bands)
            .unwrap()
    };
    let rows = [
        (SpectrumBandCount::Sixteen, Delivery::File, "queue-file.mp4"),
        (
            SpectrumBandCount::ThirtyTwo,
            Delivery::Html5,
            "queue-html.zip",
        ),
    ];
    let items: Vec<_> = rows
        .into_iter()
        .map(|(bands, delivery, name)| Item {
            delivery,
            project: sources[at(bands)].0.clone(),
            output: directory.path().join(name),
            options: options(),
        })
        .collect();
    assert_eq!(
        batch_export::run_in_language(&items, Language::German, &AtomicBool::new(false), |_| {}),
        vec![Outcome::Completed, Outcome::Completed]
    );
    same_video(
        &items[0].output,
        &references[at(SpectrumBandCount::Sixteen)].1,
    );
    let extracted = directory.path().join("queue-html");
    let contents = extract(&items[1].output, &extracted);
    assert!(
        std::str::from_utf8(&contents["index.html"])
            .unwrap()
            .contains("<html lang=\"de\"")
    );
    same_video(
        &extracted.join("video.mp4"),
        &references[at(SpectrumBandCount::ThirtyTwo)].1,
    );
    let protected: Vec<_> = items
        .iter()
        .map(|item| fs::read(&item.output).unwrap())
        .collect();
    assert!(
        batch_export::run_in_language(&items, Language::German, &AtomicBool::new(false), |_| {})
            .iter()
            .all(|outcome| matches!(outcome, Outcome::Failed(_)))
    );
    for (item, bytes) in items.iter().zip(protected) {
        assert_eq!(fs::read(&item.output).unwrap(), bytes);
    }
    for (source, bytes) in sources {
        assert_eq!(fs::read(source).unwrap(), bytes);
    }
    assert_eq!(fs::read(&fixture.path).unwrap(), audio_bytes);
    directory.close().unwrap();
}

fn cli(project: &Path, output: &Path, delivery: &str) -> std::process::Output {
    let executable = std::env::var_os("CT_SPECTRUM_MOTION_TEST_CLI")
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
            "320x120",
            "--fps",
            "20",
            "--rate",
            "crf",
            "--crf",
            "0",
        ])
        .output()
        .unwrap()
}

#[test]
fn actual_cli_file_and_html_decode_grouped_eight_band_motion_and_preserve_destinations() {
    let fixture = Fixture::new();
    let audio_bytes = fs::read(&fixture.path).unwrap();
    let directory = FailureArtifacts::new("cinetake-spectrum-delivery-");
    let project = captioned(fixture.project(SpectrumBandCount::Eight));
    let source = directory.path().join("generated.ctproj");
    project.save(&source).unwrap();
    let source_bytes = fs::read(&source).unwrap();
    let reference = reference(
        &project,
        SpectrumBandCount::Eight,
        &directory.path().join("reference.mp4"),
    );
    for (delivery, name) in [("file", "cli.mp4"), ("html", "cli.zip")] {
        let path = directory.path().join(name);
        let result = cli(&source, &path, delivery);
        assert!(
            result.status.success(),
            "stdout={} stderr={}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        let video = if delivery == "html" {
            let extracted = directory.path().join("cli-html");
            let contents = extract(&path, &extracted);
            let html = std::str::from_utf8(&contents["index.html"]).unwrap();
            assert!(html.contains("data-start=\"1\" data-end=\"1.5\""));
            assert!(html.contains("Eight &lt;sixteen&gt; &amp; thirty-two"));
            extracted.join("video.mp4")
        } else {
            path.clone()
        };
        let frames = decoded(&video);
        assert_eq!(frames.len(), 30, "whole1.5s at20fps, not project30000/1001");
        for (index, expected) in reference.iter().enumerate() {
            assert_eq!(frames[20 + index].pts, ms(1000 + index as i64 * 50));
            assert_eq!(
                frames[20 + index].rgba,
                expected.rgba,
                "actual CLI checked exposure raster"
            );
        }
        let protected = fs::read(&path).unwrap();
        assert_eq!(cli(&source, &path, delivery).status.code(), Some(2));
        assert_eq!(fs::read(&path).unwrap(), protected);
        assert_eq!(fs::read(&source).unwrap(), source_bytes);
    }
    assert_eq!(fs::read(&fixture.path).unwrap(), audio_bytes);
    directory.close().unwrap();
}
