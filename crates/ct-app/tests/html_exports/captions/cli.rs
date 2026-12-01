use super::*;
use std::fs;

fn run(source: &Path, output: &Path, mode: &str) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_cinetake-cli"))
        .current_dir(source.parent().unwrap().join("state"))
        .arg("export")
        .arg(source)
        .arg(output)
        .args([
            "--delivery",
            "html",
            "--software",
            "--audio",
            "none",
            "--resolution",
            "320x180",
            "--fps",
            "12",
            "--captions",
            mode,
        ])
        .output()
        .unwrap()
}

#[test]
fn actual_cli_soft_captions_use_whole_root_project_and_preserve_collision_and_ass_refusal() {
    let directory = tempfile::tempdir().unwrap();
    fs::create_dir(directory.path().join("state")).unwrap();
    let source = directory
        .path()
        .join(format!("Generated captions é Б.{}", ct_brand::PROJECT_EXT));
    caption_project().save(&source).unwrap();
    let source_bytes = fs::read(&source).unwrap();
    let destination = directory.path().join("soft.zip");
    let output = run(&source, &destination, "soft");
    assert!(
        output.status.success(),
        "actual Soft CLI succeeds: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let archive_bytes = fs::read(&destination).unwrap();
    let extracted = directory.path().join("extracted");
    fs::create_dir(&extracted).unwrap();
    let contents = super::super::fixture::extract(&destination, &extracted);
    fixture::assert_document(
        std::str::from_utf8(&contents["index.html"]).unwrap(),
        &fixture::expected_whole(),
    );
    fixture::assert_no_subtitle(&extracted.join("video.mp4"));
    let mut decoder = VideoDecoder::open(&extracted.join("video.mp4"), None).unwrap();
    let mut frames = 0;
    while decoder.next_frame().unwrap().is_some() {
        frames += 1;
    }
    assert_eq!(frames, 48, "CLI has no range flag: whole4s at12fps");
    drop(decoder);
    assert_eq!(run(&source, &destination, "soft").status.code(), Some(2));
    assert_eq!(fs::read(&destination).unwrap(), archive_bytes);
    let rejected = directory.path().join("ass.zip");
    assert_eq!(run(&source, &rejected, "ass").status.code(), Some(2));
    assert!(!rejected.exists());
    assert_eq!(fs::read(&source).unwrap(), source_bytes);
    let mut names: Vec<_> = fs::read_dir(directory.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    names.sort();
    let mut expected = vec![
        source.file_name().unwrap().to_owned(),
        "soft.zip".into(),
        "extracted".into(),
        "state".into(),
    ];
    expected.sort();
    assert_eq!(
        names, expected,
        "success/refusal leaves no staging artifacts"
    );
    directory.close().unwrap();
}
