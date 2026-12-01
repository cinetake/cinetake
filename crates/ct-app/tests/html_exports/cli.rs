//! Actual console process over generated files, sharing the native HTML fixture.
use super::*;
use std::{fs, process::Output};

fn cli(project: &Path, destination: &Path, extra: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cinetake-cli"))
        .current_dir(project.parent().unwrap())
        .arg("export")
        .arg(project)
        .arg(destination)
        .args([
            "--delivery",
            "html",
            "--software",
            "--audio",
            "none",
            "--resolution",
            "96x64",
            "--fps",
            "12",
        ])
        .args(extra)
        .output()
        .unwrap()
}

fn success(output: &Output) {
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn real_cli_html_uses_whole_project_clocks_and_preserves_existing_outputs() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory
        .path()
        .join(format!("Generated CLI é Б.{}", ct_brand::PROJECT_EXT));
    project().save(&source).unwrap();
    let original_source = fs::read(&source).unwrap();
    let destination = directory.path().join("cli-delivery.zip");
    success(&cli(&source, &destination, &[]));
    assert!(fs::metadata(&destination).unwrap().len() < 1024 * 1024);
    let original_zip = fs::read(&destination).unwrap();
    let unpacked = directory.path().join("on");
    fs::create_dir(&unpacked).unwrap();
    let contents = extract(&destination, &unpacked);
    let html = std::str::from_utf8(&contents["index.html"]).unwrap();
    // The CLI has no range flag: previously excluded root points are included,
    // while the child's trimmed source point is still excluded by its own clock.
    for (start, end) in [
        ("0.1", "1"),
        ("1", "2"),
        ("2", "3"),
        ("3", "3.5"),
        ("3.5", "4"),
    ] {
        assert!(html.contains(&format!("data-start=\"{start}\" data-end=\"{end}\"")));
    }
    assert_eq!(html.matches("data-start=").count(), 5);
    assert!(html.contains("Outside export"));
    assert!(html.contains("At exclusive end"));
    assert!(html.contains("Root &amp; child · Child Б"));
    assert!(html.contains("Chapter 4"));
    assert!(html.contains("Generated CLI é Б"));
    assert!(html.contains("&lt;/script&gt;&lt;img src=x onerror=alert(1)&gt;"));
    assert!(!html.contains("<img"));
    assert!(!html.contains("Trimmed child point"));
    assert!(!html.contains(directory.path().to_str().unwrap()));
    let video = unpacked.join("video.mp4");
    let info = ct_media::probe(&video).unwrap();
    assert!(info.audio.is_empty());
    assert_eq!(info.video.len(), 1);
    assert_eq!([info.video[0].width, info.video[0].height], [96, 64]);
    {
        let mut decoded = VideoDecoder::open(&video, None).unwrap();
        let mut frames = 0;
        while decoded.next_frame().unwrap().is_some() {
            frames += 1;
        }
        assert_eq!(frames, 48, "whole four seconds at explicit output12fps");
    }

    let collision = cli(&source, &destination, &[]);
    assert_eq!(
        collision.status.code(),
        Some(2),
        "destination is refused before export"
    );
    assert!(
        fs::read(&destination).unwrap() == original_zip,
        "collision must preserve the existing archive bytes"
    );
    let rejected = directory.path().join("ass-refused.zip");
    let ass = cli(&source, &rejected, &["--captions", "ass"]);
    assert_eq!(
        ass.status.code(),
        Some(2),
        "unsupported profile is explicit"
    );
    assert!(!rejected.exists());

    let off = directory.path().join("without-toc.zip");
    success(&cli(&source, &off, &["--no-chapters"]));
    let off_directory = directory.path().join("off");
    fs::create_dir(&off_directory).unwrap();
    let contents = extract(&off, &off_directory);
    let html = std::str::from_utf8(&contents["index.html"]).unwrap();
    assert!(!html.contains("<nav"));
    assert!(!html.contains("data-start"));
    assert!(
        chapters(&off_directory.join("video.mp4"))["chapters"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(
        fs::read(&source).unwrap() == original_source,
        "CLI must preserve the generated source project"
    );
    assert!(
        fs::read(&destination).unwrap() == original_zip,
        "other deliveries must preserve the first archive"
    );
    let mut files: Vec<_> = fs::read_dir(directory.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    files.sort();
    let mut expected = vec![
        source.file_name().unwrap().to_str().unwrap().to_owned(),
        "cli-delivery.zip".into(),
        "on".into(),
        "off".into(),
        "without-toc.zip".into(),
    ];
    expected.sort();
    assert_eq!(
        files, expected,
        "no staging files remain after success or refusal"
    );
    directory.close().unwrap();
}
