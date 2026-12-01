//! Real containers use the checkbox value and the dialog's root-range policy.
use super::*;
use ct_app::export_presets::{build_job, export_new_file};
use ct_model::FrameRate;
use std::{path::Path, process::Command, sync::atomic::AtomicBool};

#[path = "../../../../../tools/test_support/mp4_chapter_clock.rs"]
mod mp4_chapter_clock;
#[path = "nero.rs"]
mod nero;

#[derive(Debug, serde::Deserialize)]
struct Chapter {
    start_time: String,
    end_time: String,
    tags: ChapterTags,
}

#[derive(Debug, serde::Deserialize)]
struct ChapterTags {
    title: String,
}

fn chapters(path: &Path) -> Vec<Chapter> {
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
    #[derive(serde::Deserialize)]
    struct Probe {
        chapters: Vec<Chapter>,
    }
    serde_json::from_slice::<Probe>(&output.stdout)
        .unwrap()
        .chapters
}

pub(super) fn run() {
    let directory = tempfile::tempdir().unwrap();
    for case in [Case::Clip, Case::Nested] {
        let mut h = setup(Language::English, case);
        let before = snapshot(&mut h);
        let nested = matches!(case, Case::Nested);
        // Root selection is exported; a focused group's local selection is not.
        // Configure it before the production dialog constructor chooses its scope.
        app(&mut h).state.timeline.range = Some((Time::from_millis(1500), Time::from_millis(3000)));
        assert_eq!(!app(&mut h).doc.editor.path().is_empty(), nested);
        for format in [Format::Mp4H264, Format::MkvH264] {
            open(&mut h, directory.path(), format);
            let options = &mut app(&mut h).state.export_dialog.as_mut().unwrap().options;
            options.customize();
            options.custom.audio = None;
            options.exact_size = Some([64, 64]);
            options.frame_rate = Some(FrameRate::new(10, 1));
            options.fast_start = nested && format == Format::Mp4H264;
            h.run_idle();
            let label = ct_i18n::tr("export-chapters");
            assert_eq!(
                h.get_by_role_and_label(Role::CheckBox, &label)
                    .accesskit_node()
                    .toggled(),
                Some(Toggled::True)
            );
            for enabled in [false, true] {
                let path = directory.path().join(format!(
                    "{}-{}-{enabled}.{}",
                    case.suffix(),
                    format.id(),
                    format.extension()
                ));
                app(&mut h).state.export_dialog.as_mut().unwrap().path = path.clone();
                h.get_by_role_and_label(Role::CheckBox, &label)
                    .scroll_to_me();
                h.run_idle();
                h.get_by_role_and_label(Role::CheckBox, &label).click();
                h.run_idle();
                let options = app(&mut h)
                    .state
                    .export_dialog
                    .as_ref()
                    .unwrap()
                    .options
                    .clone();
                assert_eq!(options.chapters, enabled);
                assert_eq!(
                    options.range,
                    (!nested).then_some((Time::from_millis(1500), Time::from_millis(3000)))
                );
                let root = app(&mut h).root_project();
                let job = build_job(root, &options, path.clone()).unwrap();
                assert_eq!(job.chapters, enabled);
                assert_eq!(job.mux.fast_start, nested && format == Format::Mp4H264);
                assert_eq!(
                    job.range,
                    (
                        Time::from_millis(if nested { 0 } else { 1500 }),
                        Time::from_millis(3000)
                    )
                );
                assert!(!path.exists(), "every output is an owned new file");
                export_new_file(root, &job, &AtomicBool::new(false), |_| {}).unwrap();
                let actual = chapters(&path);
                if format == Format::Mp4H264 {
                    let info = ct_media::probe(&path).unwrap();
                    assert_eq!(info.duration, job.range.1 - job.range.0);
                }
                if enabled {
                    assert_eq!(actual.len(), 1, "{case:?}/{format:?}: {actual:?}");
                    assert_eq!(actual[0].tags.title, case.title());
                    if format == Format::Mp4H264 {
                        // Nero and the QuickTime track carry the same mapped start.
                        assert_eq!(
                            nero::read(&path),
                            Some(vec![(
                                if nested { 20_000_000 } else { 5_000_000 },
                                case.title().to_owned(),
                            )])
                        );
                        let published = std::fs::read(&path).unwrap();
                        let clock = mp4_chapter_clock::read(&published);
                        let (start, end) = if nested { (2000, 3000) } else { (500, 1500) };
                        assert_eq!(clock.movie_ms, end);
                        assert_eq!(clock.track_ms, end);
                        assert_eq!(clock.media_ms, 1000);
                        assert_eq!(clock.gap_ms, start);
                        assert_eq!(clock.selected_media_ms, 1000);
                        assert_eq!(clock.samples_ms, [(0, 1000)]);
                        assert_eq!(clock.presentation_ms, [(start, end)]);
                        assert!(
                            export_new_file(root, &job, &AtomicBool::new(false), |_| {}).is_err()
                        );
                        assert_eq!(std::fs::read(&path).unwrap(), published);
                    }
                    let expected = if nested { (2.0, 3.0) } else { (0.5, 1.5) };
                    assert_eq!(actual[0].start_time.parse::<f64>().unwrap(), expected.0);
                    // The pinned reader uses the chapter media duration as the
                    // final end unless that value is before the chapter start.
                    let reported_end = if format == Format::Mp4H264 && !nested {
                        1.0
                    } else {
                        expected.1
                    };
                    assert_eq!(actual[0].end_time.parse::<f64>().unwrap(), reported_end);
                } else {
                    assert!(actual.is_empty(), "{case:?}/{format:?}: {actual:?}");
                    if format == Format::Mp4H264 {
                        assert!(nero::read(&path).is_none(), "Off must omit the Nero box");
                    }
                }
                assert_eq!(snapshot(&mut h), before);
                assert_eq!(!app(&mut h).doc.editor.path().is_empty(), nested);
            }
            close(&mut h);
            assert_eq!(snapshot(&mut h), before);
        }
    }
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 8);
    directory.close().unwrap();
}
