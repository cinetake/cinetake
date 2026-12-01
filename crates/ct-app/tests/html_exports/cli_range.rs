//! Explicit CLI ranges use the same ordinary, HTML and SCORM Preview export clock.
use super::*;
use std::{fs, io::Read, process::Output};

fn run(project: &Path, output: &Path, delivery: &str, range: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cinetake-cli"))
        .arg("export")
        .arg(project)
        .arg(output)
        .args([
            "--delivery",
            delivery,
            "--software",
            "--audio",
            "none",
            "--resolution",
            "96x64",
            "--fps",
            "12",
            "--fast-start",
        ])
        .args(range)
        .output()
        .unwrap()
}

fn success(output: &Output) {
    assert!(
        output.status.success(),
        "stdout:{}\nstderr:{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn actual_cli_ranges_share_video_and_rebased_html_scorm_clocks_and_refuse_bad_bounds() {
    let directory = failure_artifacts::FailureArtifacts::new("cinetake-cli-ranges-");
    let project = project();
    let source = directory.path().join("Generated range é Б.ctproj");
    project.save(&source).unwrap();
    let original_source = fs::read(&source).unwrap();
    let reference = directory.path().join("reference.mp4");
    let job = export_presets::build_job(&project, &options(), reference.clone()).unwrap();
    export_presets::export_new_file(&project, &job, &AtomicBool::new(false), |_| {}).unwrap();
    // Exactly 0.5..3.5 seconds, independent of the source's 30000/1001 FPS.
    let range = ["--start-ticks", "352800000", "--end-ticks", "2469600000"];
    for delivery in ["file", "html", "scorm12"] {
        let destination = directory.path().join(format!(
            "range-{delivery}.{}",
            if delivery == "file" { "mp4" } else { "zip" }
        ));
        success(&run(&source, &destination, delivery, &range));
        let retained = fs::read(&destination).unwrap();
        let video = if delivery == "file" {
            destination.clone()
        } else {
            let mut archive = zip::ZipArchive::new(fs::File::open(&destination).unwrap()).unwrap();
            let mut html = String::new();
            archive
                .by_name("index.html")
                .unwrap()
                .read_to_string(&mut html)
                .unwrap();
            assert!(html.contains("data-start=\"0.5\" data-end=\"1.5\""));
            assert!(html.contains("data-start=\"1.5\" data-end=\"2.5\""));
            assert!(html.contains("data-start=\"2.5\" data-end=\"3\""));
            assert_eq!(html.matches("data-start=").count(), 3);
            assert!(!html.contains("At exclusive end"));
            assert!(!html.contains("Outside export"));
            if delivery == "scorm12" {
                assert!(archive.by_name("imsmanifest.xml").is_ok());
            }
            let video = directory.path().join(format!("{delivery}-video.mp4"));
            let mut bytes = Vec::new();
            archive
                .by_name("video.mp4")
                .unwrap()
                .read_to_end(&mut bytes)
                .unwrap();
            fs::write(&video, bytes).unwrap();
            video
        };
        let mut actual = VideoDecoder::open(&video, None).unwrap();
        let mut ordinary = VideoDecoder::open(&reference, None).unwrap();
        let mut count = 0;
        while let Some(frame) = actual.next_frame().unwrap() {
            let expected = ordinary
                .next_frame()
                .unwrap()
                .expect("same reference frame count");
            assert_eq!([frame.width, frame.height], [96, 64]);
            assert_eq!(frame.pts, ct_model::Time::from_rational(count, 1, 12));
            assert_eq!(frame.pts, expected.pts);
            assert_same_picture(
                &frame.rgba,
                &expected.rgba,
                &format!("{delivery} frame {count}"),
            );
            count += 1;
        }
        assert_eq!(count, 36);
        assert!(ordinary.next_frame().unwrap().is_none());
        drop((actual, ordinary));
        assert!(
            !run(&source, &destination, delivery, &range)
                .status
                .success()
        );
        assert_eq!(fs::read(&destination).unwrap(), retained);
    }
    for (index, bounds) in [
        vec!["--start-ticks", "352800000"],
        vec!["--start-ticks", "00", "--end-ticks", "705600000"],
        vec!["--start-ticks", "-1", "--end-ticks", "705600000"],
        vec!["--start-ticks", "705600000", "--end-ticks", "705600000"],
        vec!["--start-ticks", "0", "--end-ticks", "2822400001"],
    ]
    .iter()
    .enumerate()
    {
        let output = directory.path().join(format!("refused-{index}.mp4"));
        let result = run(&source, &output, "file", bounds);
        assert_eq!(result.status.code(), Some(2));
        assert!(!output.exists());
    }
    assert_eq!(fs::read(&source).unwrap(), original_source);
    directory.close().unwrap();
}
