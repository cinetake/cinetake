//! Provenance and the marking of exports, on imported packages.
//!
//! The marking is the engine's (`ct_engine::export::marking`) and is computed from
//! the project as it is edited. Here it is held against the format's reference on
//! the unedited import (`referenceMarking`, recorded in the corpus), and against
//! the files the editor's export writes, read back by FFprobe.

use super::{
    Manifest, adapter,
    confined::{Limits, test_ffmpeg, test_runtime},
    fixtures, import, job, read, validate,
};
use crate::{
    export_marking::{Outlook, Said},
    export_presets::{ExportOptions, Format, build_job, export_new_file},
};
use ct_engine::export::marking::{of_frame, of_range};
use ct_media::MetadataSupport;
use ct_model::{FrameRate, Project, Time};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

const FLICKS: i64 = 705_600_000;
const COMMENT: &str = "Contains AI-generated images and narration.";

fn quiet() -> AtomicBool {
    AtomicBool::new(false)
}

fn t(ticks: i64) -> Time {
    Time::from_ticks(ticks)
}

/// The reasons of a reference marking, and that it says "synthetic" exactly when
/// it has any.
fn reference(marking: &serde_json::Value) -> Vec<String> {
    let reasons: Vec<String> = serde_json::from_value(marking["reasons"].clone()).unwrap();
    assert_eq!(marking["synthetic"], !reasons.is_empty());
    reasons
}

/// The project with the sound tracks of these package ids muted, as a person mutes
/// them in the editor: the import names a sound track after its package id.
fn muted(project: &Project, tracks: &[String]) -> Project {
    let mut edited = project.clone();
    for track in &mut edited.timeline.tracks {
        if track
            .name
            .as_ref()
            .is_some_and(|name| tracks.contains(name))
        {
            track.muted = true;
        }
    }
    edited
}

/// The marking the editor computes for a manifest's import, range by range, beside
/// the reference's.
fn compared(manifest: &Manifest, ranges: &[fixtures::MarkingCase], name: &str) -> usize {
    let plan = import::plan(manifest);
    let imported = adapter::project(&plan, &adapter::tests::sources(manifest))
        .unwrap_or_else(|report| panic!("{name}: {report:#?}"));
    for range in ranges {
        let project = muted(&imported.project, &range.muted_tracks);
        let ours = of_range(
            &project,
            (t(range.start), t(range.end)),
            Some(plan.canvas.frame_rate),
            true,
        );
        assert_eq!(
            ours.reasons,
            reference(&range.marking),
            "{name}: {} to {} with {:?} muted",
            range.start,
            range.end,
            range.muted_tracks
        );
    }
    ranges.len()
}

/// A1-R6 on the imported example, computed from the project and compared with
/// `referenceMarking` on the same ranges: the whole timeline is marked `ai-image,
/// ai-voice`; scene 3 alone is not marked; scene 2 after its narration ended is
/// not; the whole timeline with the narration muted is marked `ai-image`.
#[test]
fn the_imported_example_is_marked_as_the_reference_marks_it() {
    let manifest = validate(&fixtures::bytes(
        "examples/manifests/valid/project-cut.json",
    ))
    .unwrap();
    let (corpus, _) = fixtures::corpus();
    let unchanged = corpus
        .cases
        .iter()
        .find(|case| case.name == "unchanged")
        .unwrap();
    let ranges = corpus.markings(unchanged);
    let said: Vec<_> = ranges
        .iter()
        .map(|range| {
            (
                range.start,
                range.end,
                range.muted_tracks.len(),
                reference(&range.marking),
            )
        })
        .collect();
    let (d, none) = (6 * FLICKS, Vec::<String>::new());
    let both = vec!["ai-image".to_owned(), "ai-voice".to_owned()];
    assert_eq!(
        said,
        [
            (0, d, 0, both),
            (4 * FLICKS, d, 0, none.clone()),
            (7 * FLICKS / 2, 4 * FLICKS, 0, none),
            (0, d, 1, vec!["ai-image".to_owned()]),
        ]
    );
    assert_eq!(compared(&manifest, &ranges, "the example"), 4);
}

/// The same over the whole corpus: for every manifest the reader admits, the
/// marking computed from the imported project is the reference's for each of the
/// four ranges, also where items are muted, silent, hidden or carry segments.
#[test]
fn imported_corpus_cases_are_marked_as_the_reference_marks_them() {
    let (corpus, recorded) = fixtures::corpus();
    let (mut cases, mut ranges) = (0, 0);
    for case in &corpus.cases {
        let Ok(manifest) = validate(&corpus.manifest(case)) else {
            continue;
        };
        let listed = corpus.markings(case);
        if listed.is_empty() {
            continue;
        }
        ranges += compared(&manifest, &listed, &case.name);
        cases += 1;
    }
    println!("marking: {cases} corpus cases, {ranges} ranges agree with the reference");
    if recorded {
        assert!(cases >= 130 && ranges >= 4 * cases, "{cases} cases");
    }
}

/// The example imported for real: a project folder with its editing copies.
fn imported(home: &Path, name: &str) -> (PathBuf, Project) {
    let runtime = test_runtime(&home.join("runtime"));
    let parent = home.join("projects");
    if !parent.is_dir() {
        std::fs::create_dir(&parent).unwrap();
    }
    let package = fixtures::path("examples/packages/project-cut.scenepkg");
    let admitted = read(&package, &quiet(), |_| {}).unwrap();
    let folder = job::destination(&parent, name).unwrap();
    let limits = Limits::of(&admitted.manifest);
    let done = job::run(&admitted, &folder, &runtime, limits, &quiet(), &|_| {})
        .unwrap_or_else(|failed| panic!("{failed:#?}"));
    let document = crate::document::Document::open(&done.project).unwrap();
    (done.project, document.root_project().clone())
}

/// What FFprobe reads of a file: its tags by their names in lower case (those of
/// the file and of its streams, where Ogg keeps them), and each stream as its
/// kind, codec and number of packets.
fn probed(path: &Path) -> (BTreeMap<String, String>, Vec<String>) {
    let output = std::process::Command::new(test_ffmpeg().with_file_name("ffprobe.exe"))
        .args(["-v", "error", "-count_packets", "-show_entries"])
        .arg("format_tags:stream_tags:stream=codec_type,codec_name,nb_read_packets,width,height,sample_rate,channels")
        .args(["-of", "default=noprint_wrappers=1"])
        .arg(path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).unwrap();
    let tags = text
        .lines()
        .filter_map(|line| line.strip_prefix("TAG:")?.split_once('='))
        .map(|(name, value)| (name.to_ascii_lowercase(), value.to_owned()))
        .collect();
    let streams = text
        .lines()
        .filter(|line| !line.starts_with("TAG:"))
        .map(str::to_owned)
        .collect();
    (tags, streams)
}

/// The three keys of the marking in a file, where it has them.
fn marking_in(tags: &BTreeMap<String, String>) -> [Option<&str>; 3] {
    ["comment", "synthetic_media", "ai_disclosure"].map(|key| tags.get(key).map(String::as_str))
}

fn export(project: &Project, options: &ExportOptions, path: &Path) {
    let job = build_job(project, options, path.to_owned()).unwrap_or_else(|e| panic!("{e:?}"));
    export_new_file(project, &job, &quiet(), |_| {}).unwrap_or_else(|e| panic!("{e}"));
}

fn mp4(range: Option<(i64, i64)>) -> ExportOptions {
    ExportOptions {
        format: Format::Mp4H264,
        hardware: false,
        range: range.map(|(start, end)| (t(start), t(end))),
        ..Default::default()
    }
}

/// The marking in the files the editor exports from the imported example: the A1-R6
/// table again, read back from MP4 files by FFprobe; an edit that removes every
/// synthetic region; and the switch, which changes the metadata and nothing else.
#[test]
fn exports_of_the_imported_example_say_what_they_contain() {
    let home = tempfile::tempdir().unwrap();
    let (file, project) = imported(home.path(), "Marked");
    let out = |name: &str| home.path().join(name);
    let d = 6 * FLICKS;

    // The project file holds the statements, in the format that can hold them.
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("\"version\": 50") && text.contains("\"provenance\""));
    let stated: Vec<_> = project
        .media
        .iter()
        .map(|item| {
            let statement = item.provenance.as_ref().expect("a statement");
            (statement.status, statement.reasons.join(","))
        })
        .collect();
    println!("project file: {stated:?}");
    assert_eq!(stated.len(), 7);

    // The whole timeline.
    export(&project, &mp4(None), &out("whole.mp4"));
    let (tags, whole) = probed(&out("whole.mp4"));
    assert_eq!(
        marking_in(&tags),
        [Some(COMMENT), Some("true"), Some("ai-image, ai-voice")]
    );
    // Scene 3 alone, and scene 2 after its narration ended.
    for (name, range) in [
        ("scene-3.mp4", (4 * FLICKS, d)),
        ("late.mp4", (7 * FLICKS / 2, 4 * FLICKS)),
    ] {
        export(&project, &mp4(Some(range)), &out(name));
        assert_eq!(marking_in(&probed(&out(name)).0), [None; 3], "{name}");
    }
    // The whole timeline with the narration track muted.
    let quieter = muted(&project, &["trk_narration".to_owned()]);
    assert_ne!(quieter, project);
    export(&quieter, &mp4(None), &out("muted.mp4"));
    let (tags, _) = probed(&out("muted.mp4"));
    assert_eq!(
        marking_in(&tags),
        [
            Some("Contains AI-generated images."),
            Some("true"),
            Some("ai-image")
        ]
    );

    // An edit that removes every synthetic region: the clips of the synthetic
    // media are deleted, and the same range is exported again.
    let mut edited = project.clone();
    let synthetic: Vec<_> = project
        .media
        .iter()
        .filter(|item| {
            item.provenance
                .as_ref()
                .is_some_and(|p| !p.reasons.is_empty())
        })
        .map(|item| item.id)
        .collect();
    assert_eq!(synthetic.len(), 3);
    let clips: Vec<_> = edited
        .timeline
        .clips_recursive()
        .iter()
        .filter(|clip| {
            clip.source
                .media_id()
                .is_some_and(|id| synthetic.contains(&id))
        })
        .map(|clip| clip.id)
        .collect();
    assert_eq!(clips.len(), 3);
    edited.timeline.delete_clips(&clips).unwrap();
    export(&edited, &mp4(None), &out("edited.mp4"));
    assert_eq!(marking_in(&probed(&out("edited.mp4")).0), [None; 3]);
    // The media are still in the project and still say what they said.
    assert_eq!(edited.media, project.media);

    // Switched off: no key of the marking, and the same streams with the same
    // numbers of packets, frames and samples.
    let off = ExportOptions {
        mark_synthetic: false,
        ..mp4(None)
    };
    export(&project, &off, &out("off.mp4"));
    let (tags, unmarked) = probed(&out("off.mp4"));
    assert_eq!(marking_in(&tags), [None; 3]);
    assert_eq!(unmarked, whole);
    println!("streams with and without the marking: {whole:?}");
    let counted = |path: &Path| {
        let mut picture = ct_media::VideoDecoder::open(path, None).unwrap();
        let mut frames = 0;
        while picture.next_frame().unwrap().is_some() {
            frames += 1;
        }
        let mut sound = ct_media::AudioDecoder::open(path, None, 48_000, 2).unwrap();
        let mut samples = 0;
        while let Some(chunk) = sound.next_chunk().unwrap() {
            samples += chunk.frames(2);
        }
        (frames, samples)
    };
    let (with, without) = (counted(&out("whole.mp4")), counted(&out("off.mp4")));
    println!("frames and sample frames: {with:?} marked, {without:?} unmarked");
    assert_eq!(with, without);
    assert_eq!(with.0, 180);
}

/// Every format the editor exports to. A file whose container keeps metadata says
/// what it contains, read back by FFprobe; one whose container keeps the comment
/// alone has the comment; a GIF and a PNG cannot carry the marking, and the editor
/// says so before the export.
#[test]
fn every_export_format_carries_the_marking_or_says_that_it_cannot() {
    let home = tempfile::tempdir().unwrap();
    let (file, project) = imported(home.path(), "Formats");
    // The first half second: the synthetic first clip and the first narration.
    let range = ["--start-ticks", "0", "--end-ticks", "352800000"];
    let outputs = [
        "mp4", "mkv", "hevc.mp4", "av1.mp4", "webm", "mov", "gif", "m4a", "mp3", "wav", "flac",
        "avi", "ogg",
    ];
    let formats = [
        Some("mp4"),
        Some("mkv"),
        Some("hevc"),
        Some("av1"),
        Some("webm"),
        Some("prores"),
        Some("gif"),
        Some("m4a"),
        Some("mp3"),
        Some("wav"),
        Some("flac"),
        None,
        None,
    ];
    let mut seen = Vec::new();
    for (extension, format) in outputs.into_iter().zip(formats) {
        let path = home.path().join(format!("out.{extension}"));
        // The options as the command line reads them, without hardware encoders.
        let mut arguments = vec![
            file.display().to_string(),
            path.display().to_string(),
            "--software".to_owned(),
        ];
        arguments.extend(range.map(str::to_owned));
        if let Some(format) = format {
            arguments.extend(["--format".to_owned(), format.to_owned()]);
        }
        let parsed = crate::cli::parse_export_args(&arguments).unwrap();
        assert!(parsed.options.mark_synthetic);
        let job = build_job(&project, &parsed.options, path.clone()).unwrap();
        if let ct_engine::export::ExportKind::Video { encoder, .. } = &job.kind
            && !ct_media::video_encoder_available(encoder)
        {
            println!("{extension}: no encoder {encoder} in this FFmpeg; not exported");
            continue;
        }
        let outlook = Outlook::of(&project, &job);
        let support = job.mux.container.metadata();
        // What this file holds of the half second: its pictures, its sound, or both.
        use ct_engine::export::ExportKind;
        let reasons = match &job.kind {
            ExportKind::Video { audio: Some(_), .. } => "ai-image, ai-voice",
            ExportKind::Video { audio: None, .. } | ExportKind::Gif => "ai-image",
            ExportKind::Audio(_) => "ai-voice",
        };
        assert_eq!(outlook.reasons(), reasons, "{extension}");
        let comment = match reasons {
            "ai-image, ai-voice" => COMMENT,
            "ai-image" => "Contains AI-generated images.",
            "ai-voice" => "Contains AI-generated narration.",
            _ => unreachable!(),
        };
        export_new_file(&project, &job, &quiet(), |_| {}).unwrap_or_else(|e| panic!("{e}"));
        let found = marking_in(&probed(&path).0).map(|value| value.map(str::to_owned));
        println!(
            "{extension}: {:?} {support:?}, in the file {found:?}, said {:?}",
            job.mux.container,
            outlook.said()
        );
        let has = [
            found[0].as_deref(),
            found[1].as_deref(),
            found[2].as_deref(),
        ];
        match support {
            MetadataSupport::Keys => {
                assert_eq!(
                    has,
                    [Some(comment), Some("true"), Some(reasons)],
                    "{extension}"
                );
                assert_eq!(outlook.said(), [Said::Marked]);
            }
            MetadataSupport::CommentOnly => {
                assert_eq!(has, [Some(comment), None, None], "{extension}");
                assert_eq!(outlook.said(), [Said::Marked, Said::CommentOnly]);
            }
            MetadataSupport::Nothing => {
                assert_eq!(has, [None; 3], "{extension}");
                assert_eq!(outlook.said(), [Said::Impossible]);
                assert!(Said::Impossible.is_warning());
            }
        }
        seen.push(job.mux.container);
    }
    // Every container the editor can choose was written at least once.
    use ct_media::Container::*;
    for container in [Mp4, Matroska, Mov, WebM, Avi, Gif, Wav, Mp3, Flac, Ogg] {
        assert!(seen.contains(&container), "{container:?} was not exported");
    }

    // A single picture is a PNG, which carries nothing: the editor knows which
    // pictures that matters for.
    assert_eq!(
        crate::export_marking::of_picture(&project, Time::ZERO).as_deref(),
        Some("ai-image")
    );
    assert_eq!(
        crate::export_marking::of_picture(&project, t(5 * FLICKS)),
        None
    );
    assert!(of_frame(&project, t(5 * FLICKS)).reasons.is_empty());

    // Switched off on the command line: said as a warning, and nothing is written.
    let mut arguments = vec![
        file.display().to_string(),
        home.path().join("off.mkv").display().to_string(),
        "--software".to_owned(),
        "--no-ai-marking".to_owned(),
    ];
    arguments.extend(range.map(str::to_owned));
    let parsed = crate::cli::parse_export_args(&arguments).unwrap();
    assert!(!parsed.options.mark_synthetic);
    let path = home.path().join("off.mkv");
    let job = build_job(&project, &parsed.options, path.clone()).unwrap();
    assert_eq!(Outlook::of(&project, &job).said(), [Said::Off]);
    assert!(Said::Off.is_warning());
    export_new_file(&project, &job, &quiet(), |_| {}).unwrap();
    assert_eq!(marking_in(&probed(&path).0), [None; 3]);
    // Every language has the words.
    for language in ct_i18n::Language::ALL {
        let known = ct_i18n::message_ids(language);
        for said in [Said::Marked, Said::Off, Said::Impossible, Said::CommentOnly] {
            assert!(known.contains(said.message()), "{language:?}");
        }
        for message in ["export-marking", "export-frame-unmarked"] {
            assert!(known.contains(message), "{language:?} lacks {message}");
        }
    }
}

/// An older project file opens unchanged and is saved with the version it had, as
/// long as no medium has provenance; with a statement it is saved as format 50 and
/// reopens with the statement.
#[test]
fn project_files_keep_their_version_until_a_medium_has_provenance() {
    use crate::document::Document;
    let home = tempfile::tempdir().unwrap();
    let (_, imported) = imported(home.path(), "Versions");
    // The imported project without its statements: an ordinary project.
    let mut plain = imported.clone();
    for item in &mut plain.media {
        item.provenance = None;
    }
    let version = plain.required_version();
    assert!(version < 50);
    let old = home
        .path()
        .join("projects")
        .join("Versions")
        .join("Old.ctproj");
    std::fs::write(&old, plain.to_json(old.parent()).unwrap()).unwrap();
    let before = std::fs::read(&old).unwrap();
    assert!(String::from_utf8_lossy(&before).contains(&format!("\"version\": {version},")));
    let mut document = Document::open(&old).unwrap();
    assert!(!document.is_dirty());
    assert_eq!(*document.root_project(), plain);
    document.save_as(&old).unwrap();
    assert_eq!(std::fs::read(&old).unwrap(), before);

    // One statement, and the same file needs the new format.
    let mut stated = plain.clone();
    stated.media[0].provenance = imported.media[0].provenance.clone();
    let new = old.with_file_name("New.ctproj");
    std::fs::write(&new, stated.to_json(new.parent()).unwrap()).unwrap();
    let text = std::fs::read_to_string(&new).unwrap();
    assert!(text.contains("\"version\": 50,"));
    let reopened = Document::open(&new).unwrap();
    assert_eq!(
        reopened.root_project().media[0].provenance,
        imported.media[0].provenance
    );
    assert_eq!(*reopened.root_project(), stated);
}

/// The media bin shows of every imported medium what its statement says.
#[test]
fn the_media_bin_shows_what_imported_media_say_about_their_origin() {
    use crate::ui::media_bin::{Stated, stated};
    let manifest = validate(&fixtures::bytes(
        "examples/manifests/valid/project-cut.json",
    ))
    .unwrap();
    let plan = import::plan(&manifest);
    let project = adapter::project(&plan, &adapter::tests::sources(&manifest))
        .unwrap()
        .project;
    let shown: Vec<_> = project
        .media
        .iter()
        .map(|item| stated(item.provenance.as_ref().unwrap()))
        .collect();
    let by = |lines: &[Stated]| {
        lines
            .iter()
            .any(|line| matches!(line, Stated::ByGenerator(name) if !name.is_empty()))
    };
    // The first clip and the two narrations are synthetic, by the generator's word.
    for (index, reason) in [(0, "ai-image"), (3, "ai-voice"), (4, "ai-voice")] {
        assert_eq!(shown[index][0], Stated::Synthetic(vec![reason.to_owned()]));
        assert!(by(&shown[index]), "{:?}", shown[index]);
    }
    for index in [1, 2, 5, 6] {
        assert!(
            !matches!(shown[index][0], Stated::Synthetic(_)),
            "{:?}",
            shown[index]
        );
    }
    for language in ct_i18n::Language::ALL {
        let known = ct_i18n::message_ids(language);
        for line in [
            Stated::Synthetic(Vec::new()),
            Stated::DeclaredNonSynthetic,
            Stated::Unknown,
            Stated::ByGenerator(String::new()),
            Stated::ByUser(String::new()),
            Stated::Segments(0),
        ] {
            assert!(known.contains(line.message()), "{language:?}");
        }
        assert!(known.contains("media-provenance-badge"));
    }
}

/// The package Cineplot's own package job wrote, where `CT_SCENE_PACKAGE_INT02`
/// names it: an export of the whole timeline is marked `ai-voice` (the narration),
/// and the outro alone is not marked.
#[test]
fn the_package_written_by_cineplot_is_marked_for_its_narration() {
    let Some(path) = std::env::var_os("CT_SCENE_PACKAGE_INT02") else {
        return;
    };
    let home = tempfile::tempdir().unwrap();
    let runtime = test_runtime(&home.path().join("runtime"));
    let admitted = read(Path::new(&path), &quiet(), |_| {}).unwrap();
    let folder = job::destination(home.path(), "Cineplot").unwrap();
    let limits = Limits::of(&admitted.manifest);
    let done = job::run(&admitted, &folder, &runtime, limits, &quiet(), &|_| {})
        .unwrap_or_else(|failed| panic!("{failed:#?}"));
    let document = crate::document::Document::open(&done.project).unwrap();
    let project = document.root_project();
    for item in &project.media {
        let statement = item.provenance.as_ref().expect("a statement");
        println!(
            "real: {} says {:?} {:?}",
            item.name, statement.status, statement.reasons
        );
    }
    let plan = import::plan(&admitted.manifest);
    let rate: FrameRate = plan.canvas.frame_rate;
    let end = project.timeline.end();
    // The outro is the last clip of the picture track.
    let outro = plan.picture.last().expect("a picture");
    let whole = of_range(project, (Time::ZERO, end), Some(rate), true);
    let alone = of_range(project, (outro.start, end), Some(rate), true);
    println!(
        "real: whole timeline {:?}; outro from tick {} alone {:?}",
        whole.reasons,
        outro.start.ticks(),
        alone.reasons
    );
    assert_eq!(whole.reasons, ["ai-voice"]);
    assert!(alone.reasons.is_empty());
    // And in the files.
    let out = |name: &str| home.path().join(name);
    export(project, &mp4(None), &out("whole.mp4"));
    let (tags, _) = probed(&out("whole.mp4"));
    assert_eq!(
        marking_in(&tags),
        [
            Some("Contains AI-generated narration."),
            Some("true"),
            Some("ai-voice")
        ]
    );
    let range = Some((outro.start.ticks(), end.ticks()));
    export(project, &mp4(range), &out("outro.mp4"));
    assert_eq!(marking_in(&probed(&out("outro.mp4")).0), [None; 3]);
}
