//! The whole import with real processes: the example package becomes a project
//! folder that the editor's ordinary project reading opens, and every way of ending
//! early leaves nothing.

use super::super::{
    Admitted, adapter,
    confined::{Fault, Limits, test_ffmpeg, test_runtime, with_fault},
    copies, fixtures, import, read, staging,
};
use super::{MEDIA, Stage, destination, run};
use serde_json::{Value, json};
use std::{
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

type Files = Vec<(String, Vec<u8>)>;

fn admitted(change: impl FnOnce(&mut Value, &mut Files)) -> (tempfile::TempDir, Admitted) {
    let (package, path) = fixtures::example_package(change);
    let admitted =
        read(&path, &AtomicBool::new(false), |_| {}).unwrap_or_else(|report| panic!("{report:#?}"));
    (package, admitted)
}

/// The names in a directory, sorted.
fn listing(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn quiet() -> AtomicBool {
    AtomicBool::new(false)
}

/// The clip again without its last frame, encoded by the FFmpeg program.
fn one_frame_less(clip: &[u8], scratch: &Path) -> Vec<u8> {
    let (from, to) = (scratch.join("whole.mp4"), scratch.join("shorter.mp4"));
    std::fs::write(&from, clip).unwrap();
    // The example's clips hold sixty frames, two seconds at thirty a second.
    let done = std::process::Command::new(test_ffmpeg())
        .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
        .arg(&from)
        .args(["-frames:v", "59"])
        .args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-an"])
        .arg(&to)
        .status()
        .expect("the FFmpeg program starts");
    assert!(done.success());
    std::fs::read(to).unwrap()
}

#[test]
fn example_package_becomes_a_project_folder_that_reopens_as_the_plan() {
    let home = tempfile::tempdir().unwrap();
    let runtime = test_runtime(&home.path().join("runtime"));
    let parent = home.path().join("projects");
    std::fs::create_dir(&parent).unwrap();
    let (_package, admitted) = admitted(|_, _| {});
    let plan = import::plan(&admitted.manifest);
    let folder = destination(&parent, "Example cut").unwrap();
    let stages = Mutex::new(Vec::new());
    let done = run(
        &admitted,
        &folder,
        &runtime,
        Limits::of(&admitted.manifest),
        &quiet(),
        &|progress| {
            let mut seen = stages.lock().unwrap();
            if seen.last() != Some(&progress.stage) {
                seen.push(progress.stage);
            }
        },
    )
    .unwrap_or_else(|failed| panic!("{failed:#?}"));
    assert_eq!(
        stages.into_inner().unwrap(),
        [
            Stage::Staging,
            Stage::Media,
            Stage::Copies,
            Stage::Project,
            Stage::Publishing
        ]
    );
    for (stage, time) in &done.timings {
        println!("example: {stage:?} {:.3} s", time.as_secs_f64());
    }
    assert_eq!(done.timings.len(), 5);

    // The parent holds the new folder and nothing else: staging is gone.
    assert!(done.left_behind.is_empty(), "{:?}", done.left_behind);
    assert_eq!(listing(&parent), ["Example cut"]);
    assert_eq!(
        (done.folder.as_path(), done.project.as_path()),
        (
            folder.as_path(),
            folder.join("Example cut.ctproj").as_path()
        )
    );
    assert_eq!(listing(&folder), ["Example cut.ctproj", MEDIA]);
    // What is published has the rules of any file written there, where the user
    // has rules of their own from above as well: nothing of the run is in them.
    std::fs::write(parent.join("own.txt"), b"own").unwrap();
    let own = super::super::confined::rules_of(&parent.join("own.txt")).unwrap();
    std::fs::remove_file(parent.join("own.txt")).unwrap();
    for name in listing(&folder.join(MEDIA)) {
        let copy = folder.join(MEDIA).join(&name);
        assert_eq!(
            super::super::confined::rules_of(&copy).unwrap(),
            own,
            "{name}"
        );
        assert!(
            !super::super::confined::test_labelled(&copy).unwrap(),
            "{name}"
        );
    }
    assert_eq!(
        super::super::confined::rules_of(&done.project).unwrap(),
        own
    );
    // The copies the plan uses are there: three clips and four sounds.
    let copies = listing(&folder.join(MEDIA));
    assert_eq!(copies.len(), 7);
    assert_eq!(
        copies
            .iter()
            .filter(|name| name.ends_with(".v0.ctcopy"))
            .count(),
        3
    );
    let bytes: u64 = copies
        .iter()
        .map(|name| {
            std::fs::metadata(folder.join(MEDIA).join(name))
                .unwrap()
                .len()
        })
        .sum();
    println!("example: project folder holds {bytes} bytes of copies");

    // Reopened through the editor's ordinary project open: the model is the plan.
    let document = crate::document::Document::open(&done.project).unwrap();
    let reopened = document.root_project();
    adapter::tests::holds(reopened, &plan, &admitted.manifest);
    for medium in &reopened.media {
        assert_eq!(medium.path.parent(), Some(folder.join(MEDIA).as_path()));
        assert_eq!(medium.info.container, "matroska,webm");
        assert!(medium.path.is_file());
    }
    assert!(reopened.missing_media().is_empty());
    assert!(!document.is_dirty());
    // What the media check adds is carried for the report, and no error is in it.
    assert!(done.media.valid && done.media.accepted);
    drop(document);

    // The project file names its media relative to itself, so the folder moves.
    let text = std::fs::read_to_string(&done.project).unwrap();
    assert!(
        text.contains("media/m0000.v0.ctcopy") || text.contains(r"media\\m0000.v0.ctcopy"),
        "relative media paths"
    );
    assert!(!text.contains(&parent.to_string_lossy().replace('\\', "\\\\")));
    let moved = parent.join("Moved");
    std::fs::rename(&folder, &moved).unwrap();
    let document = crate::document::Document::open(&moved.join("Example cut.ctproj")).unwrap();
    assert!(document.root_project().missing_media().is_empty());
    adapter::tests::holds(document.root_project(), &plan, &admitted.manifest);
    for medium in &document.root_project().media {
        assert_eq!(medium.path.parent(), Some(moved.join(MEDIA).as_path()));
    }
}

/// Every way a run ends before the folder has its name: its code, and a parent
/// directory that lists what it listed before.
#[test]
fn failures_and_cancellations_leave_nothing() {
    let home = tempfile::tempdir().unwrap();
    let runtime = test_runtime(&home.path().join("runtime"));
    let parent = home.path().join("projects");
    std::fs::create_dir(&parent).unwrap();
    // A folder of that name is there already, with something in it.
    std::fs::create_dir(parent.join("Taken")).unwrap();
    std::fs::write(parent.join("Taken").join("kept.txt"), b"not ours").unwrap();
    let before = listing(&parent);
    let ended = |label: &str, code: &str, outcome: Result<super::Done, super::Failed>| {
        let failed = outcome.expect_err(label);
        assert_eq!(
            failed.report.issues[0].code, code,
            "{label}: {:#?}",
            failed.report
        );
        assert!(
            failed.left_behind.is_empty(),
            "{label}: {:?}",
            failed.left_behind
        );
        assert_eq!(listing(&parent), before, "{label}");
        println!("{label}: {code} {}", failed.report.issues[0].message);
    };
    let (_package, example) = admitted(|_, _| {});
    let limits = Limits::of(&example.manifest);
    let new = parent.join("New");
    let go = |admitted: &Admitted,
              folder: &Path,
              limits: Limits,
              cancel: &AtomicBool,
              stop: Option<Stage>| {
        run(admitted, folder, &runtime, limits, cancel, &|progress| {
            if stop == Some(progress.stage) {
                cancel.store(true, Ordering::Release);
            }
        })
    };

    // A destination that exists, and one that is no folder name.
    ended(
        "destination exists",
        "IO-011",
        go(&example, &parent.join("Taken"), limits, &quiet(), None),
    );
    assert!(destination(&parent, "a/b").is_err() && destination(&parent, "").is_err());
    assert_eq!(
        std::fs::read(parent.join("Taken").join("kept.txt")).unwrap(),
        b"not ours"
    );

    // A medium that breaks a rule: half the declared sound.
    let (_short, short) = admitted(|_, files| {
        let sound = files
            .iter_mut()
            .find(|(path, _)| path == "media/narration-1.wav")
            .unwrap();
        let half = 44 + (sound.1.len() - 44) / 2;
        sound.1.truncate(half);
        let (riff, data) = ((half - 8) as u32, (half - 44) as u32);
        sound.1[4..8].copy_from_slice(&riff.to_le_bytes());
        sound.1[40..44].copy_from_slice(&data.to_le_bytes());
    });
    ended(
        "media rule",
        "MED-004",
        go(&short, &new, limits, &quiet(), None),
    );

    // The confinement refused by Windows.
    ended(
        "confinement",
        "SBX-001",
        with_fault(Fault::Job, || go(&example, &new, limits, &quiet(), None)),
    );
    // Not enough room on the disk.
    let full = Limits {
        disk_estimate: u64::MAX / 2,
        ..limits
    };
    ended(
        "disk floor",
        "SBX-006",
        go(&example, &new, full, &quiet(), None),
    );

    // What the editor cannot hold and only the media show: a clip one frame shorter
    // than declared passes its check inside the tolerance (MED-004), and its item
    // cannot be shown to the end. What the manifest alone shows (fades that do not
    // fit, items under 1 ms) is refused at admission and never gets here.
    let (_ends, ends) = admitted(|_, files| {
        let clip = files
            .iter_mut()
            .find(|(path, _)| path == "media/scene-1.mp4")
            .unwrap();
        clip.1 = one_frame_less(&clip.1, home.path());
    });
    ended("model", "PRF-002", go(&ends, &new, limits, &quiet(), None));
    let (_fades, fades) = fixtures::example_package(|manifest, _| {
        let second = 705_600_000u64;
        let fade = |id: &str, from: &str, to: &str| {
            json!({"id": id, "type": "fadeThroughBlack", "fromItem": from, "toItem": to,
                   "outDuration": second, "inDuration": second})
        };
        manifest["timeline"]["tracks"][0]["transitions"] =
            json!([fade("tr_1", "s1", "s2"), fade("tr_2", "s2", "s3")]);
        manifest["optionalFeatures"] = json!(["captionStyles.wordEmphasis", "loudness"]);
    });
    let Err(report) = read(&fades, &quiet(), |_| {}) else {
        panic!("admission refuses two fades of a second each in a clip of two");
    };
    let refused: Vec<_> = report
        .issues
        .iter()
        .filter(|issue| issue.code == "PRF-002")
        .map(|issue| issue.pointer.as_str())
        .collect();
    assert_eq!(refused, ["/timeline/tracks/0/items/1"]);

    // Cancelled at every stage.
    for stage in [
        Stage::Staging,
        Stage::Media,
        Stage::Copies,
        Stage::Project,
        Stage::Publishing,
    ] {
        let label = format!("cancelled at {stage:?}");
        ended(
            &label,
            "CANCELLED",
            go(&example, &new, limits, &quiet(), Some(stage)),
        );
    }

    // After all of that the same import goes through.
    let done =
        go(&example, &new, limits, &quiet(), None).unwrap_or_else(|failed| panic!("{failed:#?}"));
    assert!(done.left_behind.is_empty());
    assert_eq!(listing(&parent), ["New", "Taken"]);
}

/// A folder outside a user's own folders usually lets the people who work in it
/// modify what it holds and no more. Taking the low integrity label off a copy
/// takes the right to write its owner, which "modify" does not include, so the
/// import failed there with SBX-001 and "access denied" (INT-02, in a folder on
/// a second drive), while every test passed below the temporary
/// directory, where the user has full control.
///
/// The folder of this test has two rules, inherited by everything in it and with
/// nothing inherited from above: the user may modify, the system may do everything.
/// The launcher as it was fails there exactly as it did; with the user's rule on
/// the copies directory the import goes through, and what it publishes has the
/// rules of any file the editor writes there and nothing of the run.
#[test]
fn import_goes_through_where_the_user_may_only_modify_files() {
    use super::super::confined::{rules_of, test_labelled, test_modify_only};
    let home = tempfile::tempdir().unwrap();
    let runtime = test_runtime(&home.path().join("runtime"));
    let parent = home.path().join("modify only");
    std::fs::create_dir(&parent).unwrap();
    test_modify_only(&parent).unwrap();
    // What a file and a folder of the editor's own get there.
    std::fs::write(parent.join("own.txt"), b"own").unwrap();
    std::fs::create_dir(parent.join("own")).unwrap();
    let own_file = rules_of(&parent.join("own.txt")).unwrap();
    let own_folder = rules_of(&parent.join("own")).unwrap();
    println!("modify only: a file has {own_file:?}, a folder {own_folder:?}");
    assert_eq!((own_file.len(), own_folder.len()), (2, 2));
    // Inherited, "modify" (0x1301bf) for the user and all access for the system.
    assert!(
        own_file[0].starts_with("A;ID;0x1301bf;;;S-1-5-21-"),
        "{own_file:?}"
    );
    assert_eq!(own_file[1], "A;ID;FA;;;SY");
    let before = listing(&parent);

    let (_package, example) = admitted(|_, _| {});
    let limits = Limits::of(&example.manifest);
    let go = |admitted: &Admitted, name: &str, cancel: &AtomicBool, stop: Option<Stage>| {
        run(
            admitted,
            &parent.join(name),
            &runtime,
            limits,
            cancel,
            &|progress| {
                if stop == Some(progress.stage) {
                    cancel.store(true, Ordering::Release);
                }
            },
        )
    };
    let nothing_left = |label: &str, failed: &super::Failed| {
        assert!(
            failed.left_behind.is_empty(),
            "{label}: {:?}",
            failed.left_behind
        );
        assert_eq!(listing(&parent), before, "{label}");
    };

    // The launcher as it was, without a rule of the user's own.
    let failed = with_fault(Fault::NoRelabelRule, || {
        go(&example, "Before", &quiet(), None)
    })
    .expect_err("the label cannot be taken off");
    let said = &failed.report.issues[0];
    println!("modify only, as it was: {} {}", said.code, said.message);
    assert_eq!(said.code, "SBX-001");
    assert!(
        said.message.contains("kept the label") && said.message.contains("os error 5"),
        "{}",
        said.message
    );
    nothing_left("as it was", &failed);

    // The other ways a run ends early clean up there as anywhere: the run's rules
    // on the staged package and on the copies are taken back or go with them.
    let (_short, short) = admitted(|_, files| {
        let sound = files
            .iter_mut()
            .find(|(path, _)| path == "media/narration-1.wav")
            .unwrap();
        let half = 44 + (sound.1.len() - 44) / 2;
        sound.1.truncate(half);
        let (riff, data) = ((half - 8) as u32, (half - 44) as u32);
        sound.1[4..8].copy_from_slice(&riff.to_le_bytes());
        sound.1[40..44].copy_from_slice(&data.to_le_bytes());
    });
    let failed = go(&short, "Short", &quiet(), None).expect_err("a medium breaks a rule");
    assert_eq!(failed.report.issues[0].code, "MED-004");
    nothing_left("media rule", &failed);
    for stage in [
        Stage::Staging,
        Stage::Media,
        Stage::Copies,
        Stage::Project,
        Stage::Publishing,
    ] {
        let failed = go(&example, "Cancelled", &quiet(), Some(stage)).expect_err("cancelled");
        assert_eq!(failed.report.issues[0].code, "CANCELLED", "{stage:?}");
        nothing_left(&format!("cancelled at {stage:?}"), &failed);
    }

    // The import as it is now.
    let done = go(&example, "After", &quiet(), None).unwrap_or_else(|failed| panic!("{failed:#?}"));
    assert!(done.left_behind.is_empty());
    assert_eq!(listing(&parent), ["After", "own", "own.txt"]);
    let folder = parent.join("After");
    let media = folder.join(MEDIA);
    let copies = listing(&media);
    assert_eq!(copies.len(), 7);
    for name in &copies {
        // No label of the confined process, and the rules of any file there: the
        // run's rules for its container and for the user are in none of them.
        let copy = media.join(name);
        assert!(!test_labelled(&copy).unwrap(), "{name}");
        assert_eq!(rules_of(&copy).unwrap(), own_file, "{name}");
    }
    assert_eq!(rules_of(&done.project).unwrap(), own_file);
    for directory in [&folder, &media] {
        assert_eq!(rules_of(directory).unwrap(), own_folder, "{directory:?}");
    }
    println!(
        "modify only, published: folder and media folder {own_folder:?}, project file and copies {own_file:?}"
    );
    // The project opens from there, and its media are read.
    let document = crate::document::Document::open(&done.project).unwrap();
    assert!(document.root_project().missing_media().is_empty());
    for medium in &document.root_project().media {
        assert!(ct_media::probe(&medium.path).is_ok(), "{:?}", medium.path);
    }
}

/// The same in a folder as it is, where `CT_SCENE_IMPORT_PARENT` names one: the
/// test changes no access rule there, it works in a folder of its own inside it and
/// removes that again. For folders whose rules cannot be built by a test, such as
/// a folder on a second drive, where INT-02 failed: "modify" there comes
/// from a group, and the administrators' full control does not count for an editor
/// that is not elevated.
#[test]
fn import_goes_through_in_a_named_folder_as_it_is() {
    use super::super::confined::{rules_of, test_labelled};
    let Some(named) = std::env::var_os("CT_SCENE_IMPORT_PARENT") else {
        return;
    };
    let home = tempfile::tempdir().unwrap();
    let runtime = test_runtime(&home.path().join("runtime"));
    let own = tempfile::Builder::new()
        .prefix("scene-import-test-")
        .tempdir_in(&named)
        .unwrap();
    let parent = own.path();
    std::fs::write(parent.join("own.txt"), b"own").unwrap();
    let own_file = rules_of(&parent.join("own.txt")).unwrap();
    println!("named folder: a file of the editor's own has {own_file:?}");
    let (_package, example) = admitted(|_, _| {});
    let limits = Limits::of(&example.manifest);
    let go = |name: &str| {
        run(
            &example,
            &parent.join(name),
            &runtime,
            limits,
            &quiet(),
            &|_| {},
        )
    };
    // The launcher as it was: whether it fails says whether the folder gives the
    // user the right to write the owner of a file.
    match with_fault(Fault::NoRelabelRule, || go("Before")) {
        Ok(_) => println!("named folder, as it was: the import went through"),
        Err(failed) => {
            let said = &failed.report.issues[0];
            println!("named folder, as it was: {} {}", said.code, said.message);
            assert_eq!(said.code, "SBX-001");
            assert!(said.message.contains("kept the label"), "{}", said.message);
            assert!(failed.left_behind.is_empty());
        }
    }
    let done = go("After").unwrap_or_else(|failed| panic!("{failed:#?}"));
    assert!(done.left_behind.is_empty());
    let media = parent.join("After").join(MEDIA);
    for name in listing(&media) {
        let copy = media.join(&name);
        assert!(!test_labelled(&copy).unwrap(), "{name}");
        assert_eq!(rules_of(&copy).unwrap(), own_file, "{name}");
    }
    assert_eq!(rules_of(&done.project).unwrap(), own_file);
    println!("named folder: the project file and the copies have the same rules, and no label");
    let document = crate::document::Document::open(&done.project).unwrap();
    assert!(document.root_project().missing_media().is_empty());
}

/// The editor's process opens the copies and never a file of the package: the
/// staged package is gone before the copies are verified. A copy that is not what
/// was asked for is SBX-005.
#[test]
fn copies_are_verified_without_the_package() {
    let home = tempfile::tempdir().unwrap();
    let runtime = test_runtime(&home.path().join("runtime"));
    let (_package, admitted) = admitted(|_, _| {});
    let manifest = &admitted.manifest;
    let staged = staging::stage(&admitted, home.path(), &quiet(), |_| {}).unwrap();
    let root = staged.root().to_owned();
    let checked =
        super::super::confined::check(&staged, manifest, &runtime, Limits::of(manifest), &quiet())
            .unwrap_or_else(|report| panic!("{report:#?}"));
    // Only the copies are left of the run.
    let left = staged.remove();
    assert_eq!(left, std::slice::from_ref(&root));
    assert_eq!(listing(&root), ["copies"]);

    let sources = copies::verify(&checked.copies, &checked.media, manifest, &quiet())
        .unwrap_or_else(|report| panic!("{report:#?}"));
    assert_eq!(sources.len(), 7);
    for (source, medium) in sources.iter().zip(&manifest.media) {
        assert_eq!(source.media_id, medium.id);
        assert_eq!(source.duration, medium.duration, "{}", medium.id);
        assert_eq!(source.path.parent(), Some(checked.copies.as_path()));
    }
    let refused = |label: &str| {
        let report =
            copies::verify(&checked.copies, &checked.media, manifest, &quiet()).expect_err(label);
        assert_eq!(report.issues[0].code, "SBX-005", "{label}: {report:#?}");
        println!("{label}: {}", report.issues[0].message);
    };
    let copy = |name: &str| checked.copies.join(name);
    let original = std::fs::read(copy("m0000.v0.ctcopy")).unwrap();
    // Another clip under the name: a valid copy, with other frames than reported.
    std::fs::copy(copy("m0001.v0.ctcopy"), copy("m0000.v0.ctcopy")).unwrap();
    refused("another clip");
    // A file of the package's own format under the name of a copy: not opened.
    let package = fixtures::bytes("examples/packages/project-cut.scenepkg");
    let clip = fixtures::payloads(&package)
        .into_iter()
        .find(|(name, _)| name == "media/scene-1.mp4");
    std::fs::write(copy("m0000.v0.ctcopy"), clip.unwrap().1).unwrap();
    refused("a package file as a copy");
    // The sound of one medium under the name of another, and no copy at all.
    std::fs::write(copy("m0000.v0.ctcopy"), &original).unwrap();
    let sound = std::fs::read(copy("m0003.a0.ctcopy")).unwrap();
    std::fs::copy(copy("m0005.a0.ctcopy"), copy("m0003.a0.ctcopy")).unwrap();
    refused("another sound");
    std::fs::remove_file(copy("m0003.a0.ctcopy")).unwrap();
    refused("no copy");
    std::fs::write(copy("m0003.a0.ctcopy"), sound).unwrap();
    copies::verify(&checked.copies, &checked.media, manifest, &quiet()).unwrap();
    let cancel = AtomicBool::new(true);
    let report = copies::verify(&checked.copies, &checked.media, manifest, &cancel).unwrap_err();
    assert_eq!(report.issues[0].code, "CANCELLED");
}

/// The cost of a whole import, measured once for the report of this step: the
/// example package, and a package of the three video files that
/// `CT_SCENE_IMPORT_CLIPS` names as a directory (`scene-1.mp4` and `scene-3.mp4`
/// of twenty seconds, `scene-2.mp4` of twenty and a half, 1920x1080 at 30 frames
/// per second). `CT_SCENE_MEDIA_CLI` names the console binary to confine, and
/// `CT_SCENE_IMPORT_KEEP` a directory that keeps the project folders.
#[test]
#[ignore = "a measurement, run by hand"]
fn import_measurement() {
    let home = tempfile::tempdir().unwrap();
    let runtime = match std::env::var_os("CT_SCENE_MEDIA_CLI") {
        Some(console) => {
            super::super::confined::test_console(Path::new(&console), &home.path().join("runtime"))
        }
        None => test_runtime(&home.path().join("runtime")),
    };
    let kept = std::env::var_os("CT_SCENE_IMPORT_KEEP").map(std::path::PathBuf::from);
    let parent = kept.clone().unwrap_or_else(|| home.path().join("projects"));
    std::fs::create_dir_all(&parent).unwrap();
    let measure = |label: &str, admitted: &Admitted| {
        let folder = destination(&parent, label).unwrap();
        let started = std::time::Instant::now();
        let done = run(
            admitted,
            &folder,
            &runtime,
            Limits::of(&admitted.manifest),
            &quiet(),
            &|_| {},
        )
        .unwrap_or_else(|failed| panic!("{failed:#?}"));
        println!(
            "{label}: stage, check, verify, build and publish in {:.2} s",
            started.elapsed().as_secs_f64()
        );
        for (stage, time) in &done.timings {
            println!("{label}: {stage:?} {:.2} s", time.as_secs_f64());
        }
        let media = listing(&folder.join(MEDIA));
        let bytes: u64 = media
            .iter()
            .map(|name| {
                std::fs::metadata(folder.join(MEDIA).join(name))
                    .unwrap()
                    .len()
            })
            .sum();
        let project = std::fs::metadata(&done.project).unwrap().len();
        println!(
            "{label}: project folder of {} bytes ({} media files, project file {project} bytes)",
            bytes + project,
            media.len()
        );
        for issue in &done.media.issues {
            println!(
                "{label}: media check says {} {}: {}",
                issue.code, issue.pointer, issue.message
            );
        }
        assert!(done.left_behind.is_empty());
    };
    let started = std::time::Instant::now();
    let (_package, example) = admitted(|_, _| {});
    println!(
        "example: built and admitted in {:.2} s",
        started.elapsed().as_secs_f64()
    );
    measure("example", &example);

    let Some(clips) = std::env::var_os("CT_SCENE_IMPORT_CLIPS") else {
        return;
    };
    let clips = Path::new(&clips);
    let (package, path) = fixtures::example_package(|manifest, files| {
        let second = 705_600_000u64;
        manifest["canvas"]["width"] = json!(1920);
        manifest["canvas"]["height"] = json!(1080);
        for (index, halves) in [40u64, 41, 40].into_iter().enumerate() {
            let medium = &mut manifest["media"][index];
            medium["width"] = json!(1920);
            medium["height"] = json!(1080);
            medium["duration"] = json!(halves * second / 2);
            let name = format!("media/scene-{}.mp4", index + 1);
            let bytes = std::fs::read(clips.join(format!("scene-{}.mp4", index + 1))).unwrap();
            files.iter_mut().find(|(path, _)| *path == name).unwrap().1 = bytes;
        }
        let timeline = &mut manifest["timeline"];
        timeline["duration"] = json!(60 * second);
        for (index, item) in timeline["tracks"][0]["items"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .enumerate()
        {
            item["start"] = json!(index as u64 * 20 * second);
            item["duration"] = json!(20 * second);
        }
    });
    let started = std::time::Instant::now();
    let big = read(&path, &quiet(), |_| {}).unwrap_or_else(|report| panic!("{report:#?}"));
    println!(
        "sixty seconds: package of {} bytes admitted in {:.2} s",
        std::fs::metadata(&path).unwrap().len(),
        started.elapsed().as_secs_f64()
    );
    measure("sixty seconds", &big);
    // The admitted package holds its file; it goes before the directory does.
    drop(big);
    package.close().expect("the package directory is removed");
}

/// A package that the package job of Cineplot wrote, run through the whole import
/// where `CT_SCENE_PACKAGE_INT02` names it (`fine-cut-e2e.scenepkg` of the planning
/// repository; it is not copied here). What the project then holds is said value
/// by value.
#[test]
fn package_written_by_cineplot_becomes_the_project_it_describes() {
    use ct_model::{Easing, Time, transition::TransitionKind};
    use sha2::{Digest, Sha256};
    let Some(path) = std::env::var_os("CT_SCENE_PACKAGE_INT02") else {
        return;
    };
    let path = Path::new(&path);
    let digest: String = Sha256::digest(std::fs::read(path).unwrap())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(
        digest,
        "4578eecc1d6672236ab2e95096103d7c1feb7cc588b0b626e61e1ba3c5113fff"
    );
    let admitted = read(path, &quiet(), |_| {}).unwrap_or_else(|report| panic!("{report:#?}"));
    for issue in &admitted.manifest.report.issues {
        println!(
            "real: admission says {} {}: {}",
            issue.code, issue.pointer, issue.message
        );
    }
    let plan = import::plan(&admitted.manifest);
    for line in &plan.report {
        println!(
            "real: import report {:?} {} {:?}",
            line.kind, line.subject, line.objects
        );
    }
    let home = tempfile::tempdir().unwrap();
    let runtime = match std::env::var_os("CT_SCENE_MEDIA_CLI") {
        Some(console) => {
            super::super::confined::test_console(Path::new(&console), &home.path().join("runtime"))
        }
        None => test_runtime(&home.path().join("runtime")),
    };
    let parent = home.path().join("projects");
    std::fs::create_dir(&parent).unwrap();
    let folder = destination(&parent, "Fine cut").unwrap();
    let started = std::time::Instant::now();
    let limits = Limits::of(&admitted.manifest);
    let done = run(&admitted, &folder, &runtime, limits, &quiet(), &|_| {})
        .unwrap_or_else(|failed| panic!("{failed:#?}"));
    println!("real: imported in {:.2} s", started.elapsed().as_secs_f64());
    for (stage, time) in &done.timings {
        println!("real: {stage:?} {:.2} s", time.as_secs_f64());
    }
    for note in &done.notes {
        println!("real: adapter note {:?} {:?}", note.kind, note.objects);
    }
    for issue in &done.media.issues {
        println!(
            "real: media check says {} {}: {}",
            issue.code, issue.pointer, issue.message
        );
    }
    assert!(done.left_behind.is_empty());
    assert_eq!(listing(&parent), ["Fine cut"]);
    let media = listing(&folder.join(MEDIA));
    let bytes: u64 = media
        .iter()
        .map(|name| {
            let file = folder.join(MEDIA).join(name);
            std::fs::metadata(file).unwrap().len()
        })
        .sum();
    println!(
        "real: {} media files, {bytes} bytes: {media:?}",
        media.len()
    );

    let document = crate::document::Document::open(&done.project).unwrap();
    let project = document.root_project();
    adapter::tests::holds(project, &plan, &admitted.manifest);
    // The canvas.
    let settings = &project.settings;
    assert_eq!(
        (settings.canvas, settings.sample_rate),
        ([1920, 1080], 48_000)
    );
    assert_eq!((settings.frame_rate.num, settings.frame_rate.den), (30, 1));
    // The media: 98, 45 and 450 frames, 52,640 samples at 16 kHz, 948,800 at 48 kHz.
    let frame = 705_600_000i64 / 30;
    let lengths: Vec<i64> = project
        .media
        .iter()
        .map(|medium| medium.info.duration.ticks())
        .collect();
    assert_eq!(
        lengths,
        [
            98 * frame,
            45 * frame,
            450 * frame,
            52_640 * 44_100,
            948_800 * 14_700
        ]
    );
    for medium in &project.media {
        let (video, audio) = (medium.info.video.first(), medium.info.audio.first());
        println!(
            "real: medium {} {} ticks, picture {:?}, sound {:?}",
            medium.name,
            medium.info.duration.ticks(),
            video.map(|v| (
                &v.codec,
                v.width,
                v.height,
                v.frame_rate.map(|r| (r.num, r.den))
            )),
            audio.map(|a| (&a.codec, a.sample_rate, a.channels))
        );
    }
    // The picture track: three clips, a fade through black of eleven frames each
    // way between the first two, a hard cut before the third.
    let tracks = &project.timeline.tracks;
    assert_eq!(tracks.len(), 3);
    let picture = &tracks[2];
    let placed: Vec<_> = picture
        .clips
        .iter()
        .map(|clip| {
            (
                clip.start.ticks(),
                clip.duration.ticks(),
                clip.source_in.ticks(),
            )
        })
        .collect();
    assert_eq!(
        placed,
        [
            (0, 2_304_960_000, 0),
            (2_304_960_000, 1_058_400_000, 0),
            (3_363_360_000, 10_584_000_000, 0)
        ]
    );
    let fade = picture.transition_between(0).unwrap();
    assert_eq!(fade.kind, TransitionKind::FadeThroughBlack);
    assert_eq!(
        (fade.duration.ticks(), fade.easing),
        (2 * 258_720_000, None)
    );
    assert_eq!(picture.transition_between(1), None);
    assert!(!picture.hidden);
    // The narration: one clip that fades out in a straight line over its last
    // 305,760,000 ticks; the music: one clip over the whole timeline.
    let (narration, music) = (&tracks[1], &tracks[0]);
    assert_eq!(narration.name.as_deref(), Some("trk_narration"));
    assert_eq!(music.name.as_deref(), Some("trk_music"));
    assert_eq!((narration.volume, music.volume), (1.0, 1.0));
    assert!(!narration.muted && !music.muted);
    let spoken = &narration.clips[0];
    assert_eq!(
        (spoken.start.ticks(), spoken.duration.ticks()),
        (0, 2_257_920_000)
    );
    let keys: Vec<_> = spoken
        .audio
        .volume
        .keyframes
        .iter()
        .map(|key| (key.time.ticks(), key.value, key.easing))
        .collect();
    assert_eq!(
        keys,
        [
            (0, 1.0, Easing::Linear),
            (2_257_920_000 - 305_760_000, 1.0, Easing::Linear),
            (2_257_920_000, 0.0, Easing::Linear)
        ]
    );
    let played = &music.clips[0];
    assert_eq!(
        (played.start.ticks(), played.duration.ticks()),
        (0, 13_947_360_000)
    );
    assert!(!played.audio.volume.is_animated() && played.audio.volume.value == 1.0);
    // Two cues in the style of the package; no chapters, so no markers.
    let cues = &project.timeline.captions.cues;
    assert_eq!(cues.len(), 2);
    for cue in cues {
        println!(
            "real: cue {}..{} {:?} size {} margin {} colour {:?} outline {:?}",
            cue.start.ticks(),
            cue.end.ticks(),
            cue.text,
            cue.style.text.size,
            cue.style.margin,
            cue.style.text.color,
            cue.style
                .text
                .outline
                .map(|outline| (outline.color, outline.width))
        );
    }
    assert_eq!(cues[0].style.text.color, [0xff, 0xee, 0x00, 0xff]);
    assert!(project.timeline.markers.is_empty());
    let end = Time::from_ticks(13_947_360_000);
    let clips = tracks.iter().flat_map(|track| &track.clips);
    assert_eq!(clips.map(|clip| clip.end()).max(), Some(end));
    // Where the media came from, on the media items of the project file.
    for (stored, medium) in project.media.iter().zip(&plan.media) {
        let provenance = stored.provenance.as_ref().expect("a statement");
        println!(
            "real: provenance of {} is {:?} {:?}",
            medium.id, provenance.status, provenance.reasons
        );
    }
}

/// The package of INT-02 itself, where `CT_SCENE_PACKAGE_INT02_PACKAGE` names it
/// (`int02.scenepkg` of the planning repository; it is not copied here): admitted,
/// imported whole, and held against what Cineplot says it put into it. A crossfade
/// in `stillFrame` mode falls back to a cut and is reported; a fade through black
/// of fifteen frames each way is one transition of thirty; some caption cues have
/// words and some have none.
#[test]
fn int02_package_becomes_the_project_it_describes() {
    use super::super::import::{CutKind, LineKind};
    use sha2::{Digest, Sha256};
    let Some(path) = std::env::var_os("CT_SCENE_PACKAGE_INT02_PACKAGE") else {
        return;
    };
    let path = Path::new(&path);
    let bytes = std::fs::read(path).unwrap();
    let digest: String = Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert!(
        matches!(
            (bytes.len(), digest.as_str()),
            (
                1_812_775,
                "f02777177a221215cf706bfc987b0be8b2608647f193c3ef5370b3bf41b1bcf6"
            ) | (
                1_812_792,
                "d5e489d28b984cfb676f158266c668d39b4dd63a07a42cabde5ba67749c03b39"
            )
        ),
        "expected the retained INT-02 v1 or v2 package"
    );
    let admitted = read(path, &quiet(), |_| {}).unwrap_or_else(|report| panic!("{report:#?}"));
    let manifest = &admitted.manifest;
    for issue in &manifest.report.issues {
        println!(
            "int02: admission says {} {}: {}",
            issue.code, issue.pointer, issue.message
        );
    }
    let plan = import::plan(manifest);
    for line in &plan.report {
        println!(
            "int02: import report {:?} {} {:?}",
            line.kind, line.subject, line.objects
        );
    }
    let canvas = &plan.canvas;
    println!(
        "int02: canvas {}x{} at {}/{}, {} picture clips, {} cuts, {} sound tracks",
        canvas.width,
        canvas.height,
        canvas.frame_rate.num,
        canvas.frame_rate.den,
        plan.picture.len(),
        plan.cuts.len(),
        plan.sound.len()
    );
    // The crossfade fell back to a cut, and the report says which transition.
    let approximated: Vec<_> = plan
        .report
        .iter()
        .filter(|line| line.kind == LineKind::Approximation)
        .map(|line| line.subject.as_str())
        .collect();
    assert!(
        approximated.contains(&"transitions.dissolve"),
        "{approximated:?}"
    );
    assert!(plan.cuts.iter().any(|cut| cut.kind == CutKind::Cut));
    // One fade through black, fifteen frames each way.
    let frame = |frames: i64| {
        frames * 705_600_000 * i64::from(canvas.frame_rate.den) / i64::from(canvas.frame_rate.num)
    };
    let fades: Vec<_> = plan
        .cuts
        .iter()
        .filter_map(|cut| match cut.kind {
            CutKind::FadeThroughBlack { half } => Some(half.ticks()),
            CutKind::Cut => None,
        })
        .collect();
    assert_eq!(fades, [frame(15)], "fades through black");
    // Cues with words and cues without.
    let cues = manifest.raw["timeline"]["captionTracks"][0]["cues"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    let with_words = cues.iter().filter(|cue| cue.get("words").is_some()).count();
    println!(
        "int02: {} caption cues, {with_words} of them with words",
        cues.len()
    );
    assert!(with_words > 0 && with_words < cues.len());

    let home = tempfile::tempdir().unwrap();
    let runtime = test_runtime(&home.path().join("runtime"));
    let parent = home.path().join("projects");
    std::fs::create_dir(&parent).unwrap();
    let folder = destination(&parent, "INT-02").unwrap();
    let done = run(
        &admitted,
        &folder,
        &runtime,
        Limits::of(manifest),
        &quiet(),
        &|_| {},
    )
    .unwrap_or_else(|failed| panic!("{failed:#?}"));
    for (stage, time) in &done.timings {
        println!("int02: {stage:?} {:.3} s", time.as_secs_f64());
    }
    for issue in &done.media.issues {
        println!(
            "int02: media check says {} {}: {}",
            issue.code, issue.pointer, issue.message
        );
    }
    for note in &done.notes {
        println!("int02: note {:?} {:?}", note.kind, note.objects);
    }
    let document = crate::document::Document::open(&done.project).unwrap();
    let project = document.root_project();
    adapter::tests::holds(project, &plan, manifest);
    assert!(project.missing_media().is_empty());
    for (item, medium) in project.media.iter().zip(&plan.media) {
        let statement = item.provenance.as_ref().expect("a statement");
        let (video, audio) = (item.info.video.first(), item.info.audio.first());
        println!(
            "int02: {} is {:?} {:?}, copy {} ({}), {} ticks",
            medium.id,
            statement.status,
            statement.reasons,
            item.path.file_name().unwrap().to_string_lossy(),
            video.map_or_else(
                || audio.map_or_else(String::new, |a| format!(
                    "{} Hz, {} ch",
                    a.sample_rate, a.channels
                )),
                |v| format!("{}x{}", v.width, v.height)
            ),
            item.info.duration.ticks()
        );
        assert!(ct_media::editing_copy::named(&item.path));
    }
    // What an export of the whole timeline would say.
    let end = project.timeline.end();
    let marking = ct_engine::export::marking::of_range(
        project,
        (ct_model::Time::ZERO, end),
        Some(canvas.frame_rate),
        true,
    );
    assert_eq!(marking.reasons, ["ai-image", "ai-voice"]);
    println!(
        "int02: timeline ends at tick {}; an export of all of it is marked {:?}",
        end.ticks(),
        marking.reasons
    );
}
