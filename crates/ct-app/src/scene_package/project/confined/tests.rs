//! Evidence for the confinement (spec 13.2), with real processes. The confined
//! process of these tests is this test binary, started again by the launcher under
//! test: `confined_child` below is its entry. Only in that test build can it answer
//! a probe (read this file, connect to that port, write there, allocate, spin), so
//! the shipped child has no such mode.

use super::super::media::{Container, Measured};
use super::super::{Format, Severity, fixtures, read, staging};
use super::{Answer, Asked, Limits, RESULT_HANDLE, Request, Runtime, ask, check, child};
use serde_json::{Value, json};
use std::{
    cell::Cell,
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};

/// More frames or samples than any test file holds, and still a number a strict
/// JSON reader takes.
const UNBOUNDED: u64 = 1 << 40;

/// The files of a package under construction: package path and bytes.
type Files = Vec<(String, Vec<u8>)>;

/// A refusal by Windows that a test asks the launcher to run into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::scene_package::project) enum Fault {
    /// No container can be registered.
    Container,
    /// The job does not accept the process.
    Job,
    /// The user gets no rule of their own on the copies directory: the launcher
    /// as it was before a folder that only lets the user modify files showed that
    /// it needs one.
    NoRelabelRule,
}

thread_local! {
    static FAULT: Cell<Option<Fault>> = const { Cell::new(None) };
}

pub(super) fn fault() -> Option<Fault> {
    FAULT.with(Cell::get)
}

/// The entry of the confined process in this test build. It does nothing when the
/// test binary runs it as an ordinary ignored test.
#[test]
#[ignore = "runs only as the confined process of the evidence tests"]
fn confined_child() {
    if std::env::var_os(RESULT_HANDLE).is_some() {
        std::process::exit(child::serve(probe));
    }
}

/// What the process finds it can do, tried for real from inside the container.
fn probe(question: &Value) -> Option<Value> {
    let paths = |name: &str| -> Vec<PathBuf> {
        question[name]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(Value::as_str)
                    .map(PathBuf::from)
                    .collect()
            })
            .unwrap_or_default()
    };
    let outcome = |result: std::io::Result<()>| match result {
        Ok(()) => "done".to_owned(),
        Err(error) => format!("refused: {error}"),
    };
    let read: Vec<_> = paths("read")
        .iter()
        .map(|path| outcome(std::fs::read(path).map(drop)))
        .collect();
    let write: Vec<_> = paths("write")
        .iter()
        .map(|path| outcome(std::fs::write(path, b"written by the confined process")))
        .collect();
    let connect = question["connect"]
        .as_u64()
        .map(|port| outcome(std::net::TcpStream::connect(("127.0.0.1", port as u16)).map(drop)));
    let spawn = (question["spawn"] == true).then(|| {
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default());
        let mut command = std::process::Command::new(system.join("System32").join("cmd.exe"));
        outcome(command.args(["/c", "exit"]).spawn().map(drop))
    });
    if let Some(megabytes) = question["fill"].as_u64() {
        // Megabytes into one file of the copies directory, a megabyte at a time.
        let file = PathBuf::from(question["fillAt"].as_str().unwrap_or_default());
        if let Ok(mut file) = std::fs::File::create(file) {
            for _ in 0..megabytes {
                if file.write_all(&[7u8; 1024 * 1024]).is_err() {
                    break;
                }
            }
            let _ = file.flush();
        }
    }
    if let Some(megabytes) = question["allocate"].as_u64() {
        // Commit memory until Windows refuses; the allocator then ends the process.
        let mut held = Vec::new();
        for _ in 0..megabytes / 16 {
            held.push(vec![1u8; 16 * 1024 * 1024]);
        }
        std::hint::black_box(&held);
    }
    if question["spin"] == true {
        loop {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    Some(json!({"read": read, "write": write, "connect": connect, "spawn": spawn}))
}

/// The directory of the FFmpeg libraries this test binary itself loaded.
fn libraries() -> PathBuf {
    std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .find(|directory| {
            std::fs::read_dir(directory).is_ok_and(|entries| {
                entries
                    .flatten()
                    .any(|entry| entry.file_name().to_string_lossy().starts_with("avcodec-"))
            })
        })
        .expect("the FFmpeg libraries are on PATH for the tests")
}

/// Runs `work` while the launcher of this thread runs into `fault`.
pub(in crate::scene_package::project) fn with_fault<T>(
    fault: Fault,
    work: impl FnOnce() -> T,
) -> T {
    FAULT.with(|cell| cell.set(Some(fault)));
    let done = work();
    FAULT.with(|cell| cell.set(None));
    done
}

/// A runtime below `cache`: the console binary as the confined process, as in an
/// installation. For measurements run by hand.
pub(in crate::scene_package::project) fn console(console: &Path, cache: &Path) -> Runtime {
    super::runtime::prepare(console, &libraries(), cache, vec![super::SUBCOMMAND.into()])
        .unwrap_or_else(|report| panic!("{report:#?}"))
}

/// A runtime below `cache`: this test binary as the confined process.
pub(in crate::scene_package::project) fn runtime(cache: &Path) -> Runtime {
    let arguments = [
        "scene_package::project::confined::tests::confined_child",
        "--exact",
        "--ignored",
        "--nocapture",
        "--test-threads=1",
    ];
    super::runtime::prepare(
        &std::env::current_exe().unwrap(),
        &libraries(),
        cache,
        arguments.iter().map(Into::into).collect(),
    )
    .unwrap_or_else(|report| panic!("{report:#?}"))
}

const GENEROUS: Limits = Limits {
    memory_bytes: 2 * 1024 * 1024 * 1024,
    wall_time: Duration::from_secs(120),
    disk_floor: 0,
    disk_estimate: 0,
    copies_bytes: u64::MAX,
};

/// Asks the probe one question in a confined process that may read `package` and
/// write `copies`.
fn question(
    runtime: &Runtime,
    package: &Path,
    copies: &Path,
    probe: Value,
    limits: Limits,
) -> Result<Value, super::Report> {
    let request = Request {
        package: package.to_owned(),
        copies: copies.to_owned(),
        media: Vec::new(),
        probe: Some(probe),
    };
    ask(&request, runtime, limits, &AtomicBool::new(false))
        .map(|answer: Answer| answer.probe.expect("the probe answers"))
}

fn codes(report: &super::Report) -> Vec<&str> {
    report
        .issues
        .iter()
        .filter(|issue| issue.severity == Severity::Error)
        .map(|issue| issue.code.as_str())
        .collect()
}

/// Stages a variant of the example package and has its media checked.
fn checked(
    runtime: &Runtime,
    work: &Path,
    change: impl FnOnce(&mut Value, &mut Files),
) -> Result<(super::Checked, staging::Staged, super::super::Manifest), super::Report> {
    let (_package, path) = fixtures::example_package(change);
    let admitted =
        read(&path, &AtomicBool::new(false), |_| {}).unwrap_or_else(|report| panic!("{report:#?}"));
    let staged = staging::stage(&admitted, work, &AtomicBool::new(false), |_| {})
        .unwrap_or_else(|failure| panic!("{failure:#?}"));
    let limits = Limits::of(&admitted.manifest);
    match check(
        &staged,
        &admitted.manifest,
        runtime,
        limits,
        &AtomicBool::new(false),
    ) {
        Ok(checked) => Ok((checked, staged, admitted.manifest.clone())),
        Err(report) => {
            // A failed check leaves no copies; staging is removed without a rest.
            assert!(!staged.root().join(super::COPIES).exists());
            assert!(staged.remove().is_empty());
            Err(report)
        }
    }
}

fn replace(files: &mut [(String, Vec<u8>)], name: &str, bytes: Vec<u8>) {
    files
        .iter_mut()
        .find(|(path, _)| path == name)
        .expect("a file of the example")
        .1 = bytes;
}

/// A canonical WAV file of mono samples at 24 kHz, like the example's narrations.
fn wav(format: u16, bits: u16, frames: u32) -> Vec<u8> {
    let data = frames * u32::from(bits / 8);
    let mut bytes = Vec::new();
    bytes.extend(b"RIFF");
    bytes.extend((36 + data).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(format.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(24000u32.to_le_bytes());
    bytes.extend((24000 * u32::from(bits / 8)).to_le_bytes());
    bytes.extend((bits / 8).to_le_bytes());
    bytes.extend(bits.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend(data.to_le_bytes());
    bytes.resize(bytes.len() + data as usize, 0);
    bytes
}

/// The time limit follows the declared work: the pixels of every frame and the
/// seconds of every sound stream.
#[test]
fn limits_grow_with_the_declared_media() {
    let manifest = |change: &dyn Fn(&mut Value)| {
        let mut manifest = fixtures::json("examples/manifests/valid/project-cut.json");
        change(&mut manifest);
        super::super::validate(&serde_json::to_vec(&manifest).unwrap())
            .unwrap_or_else(|report| panic!("{report:#?}"))
    };
    let example = Limits::of(&manifest(&|_| {}));
    assert_eq!(example.memory_bytes, super::MEMORY_LIMIT);
    // Seconds of small clips and of sound: little more than the base.
    let extra = example.wall_time - super::TIME_BASE;
    assert!(
        Duration::ZERO < extra && extra < Duration::from_secs(60),
        "{extra:?}"
    );
    // The same clips declared for an hour each: an hour of 160x90 at 30 frames per
    // second is 1,555,200,000 pixels, 777 seconds at the slowest accepted pace.
    let hour = 705_600_000u64 * 3600;
    let longer = Limits::of(&manifest(&|manifest| {
        for medium in manifest["media"].as_array_mut().unwrap().iter_mut().take(3) {
            medium["duration"] = json!(hour);
        }
    }));
    let per_clip = 160 * 90 * 30 * 3600 / super::PIXELS_PER_SECOND;
    let difference = (longer.wall_time - example.wall_time).as_secs();
    assert!(
        difference.abs_diff(3 * per_clip) < 60,
        "{difference} for {per_clip} per clip"
    );
}

/// Every evidence the specification asks for, in one test so that the runtime (a
/// copy of this binary and of the FFmpeg libraries) is made once.
#[test]
fn confined_media_check_evidence() {
    let home = tempfile::tempdir().unwrap();
    let work = home.path().join("work");
    std::fs::create_dir(&work).unwrap();
    let runtime = runtime(&home.path().join("runtime"));
    // A second preparation finds the complete copy and makes no other.
    assert_eq!(
        self::runtime(&home.path().join("runtime")).directory,
        runtime.directory
    );
    assert_eq!(
        std::fs::read_dir(home.path().join("runtime"))
            .unwrap()
            .count(),
        1
    );

    valid_example_passes_with_its_copies(&runtime, &work);
    container_reads_and_writes_only_its_directories(&runtime, home.path());
    limits_end_the_process(&runtime, home.path());
    disk_limits_end_the_run(&runtime, home.path());
    registrations_of_dead_launchers_are_removed(&runtime, home.path());
    launcher_refusals_are_errors(&runtime, home.path());
    process_started_without_the_launcher_reads_nothing(&runtime, home.path());
    refused_files_never_reach_a_demuxer(&runtime, &work);
    longer_media_are_not_read_to_their_end(&runtime, &work);
    colour_of_a_copy_is_the_colour_of_its_source(&runtime, home.path());
    sound_in_mp4_is_as_long_as_its_container_presents(&runtime, &work);
    unevenly_spaced_frames_are_refused(&runtime, &work);
    media_that_break_a_rule_fail_with_its_code(&runtime, &work);
    format_examples_fail_with_their_codes(&runtime, &work);

    // Nothing is left of any run but the runtime, which the test owns: no staged
    // package, and no container registered with Windows.
    assert_eq!(std::fs::read_dir(&work).unwrap().count(), 0);
    assert_eq!(registered_containers(), [] as [String; 0]);
    // And the runtime goes with the test's own directory, rules and all.
    home.close().expect("the test's directory is removed");
}

/// The same program, started as an ordinary process with a request that would have
/// it write a file: it finds itself outside a container and ends before it reads
/// the request.
fn process_started_without_the_launcher_reads_nothing(runtime: &Runtime, home: &Path) {
    use std::process::{Command, Stdio};
    let marker = home.join("unconfined.bin");
    let request = Request {
        package: home.to_owned(),
        copies: home.to_owned(),
        media: Vec::new(),
        probe: Some(json!({"write": [marker]})),
    };
    let mut process = Command::new(&runtime.executable)
        .args(&runtime.arguments)
        .current_dir(&runtime.directory)
        .env(RESULT_HANDLE, "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut input = process.stdin.take().unwrap();
    let _ = input.write_all(&serde_json::to_vec(&request).unwrap());
    drop(input);
    let status = process.wait().unwrap();
    assert_eq!(status.code(), Some(child::NOT_CONFINED));
    assert!(!marker.exists(), "the process ran unconfined");
    println!("without the launcher: exit code {:?}", status.code());
}

/// The disk: room before the start, a floor of free space while the process runs,
/// and no more bytes of copies than the declared media allow.
fn disk_limits_end_the_run(runtime: &Runtime, home: &Path) {
    let (package, copies) = (home.join("disk-package"), home.join("disk-copies"));
    std::fs::create_dir(&package).unwrap();
    std::fs::create_dir(&copies).unwrap();
    let megabyte = 1024 * 1024u64;
    let fill = |megabytes: u64| json!({"fill": megabytes, "fillAt": copies.join("fill.bin"), "spin": true});
    // Not enough room for what the copies are expected to need: nothing starts.
    let limits = Limits {
        disk_estimate: u64::MAX / 2,
        ..GENEROUS
    };
    let marker = json!({"write": [copies.join("ran.bin")]});
    let report = question(runtime, &package, &copies, marker, limits).unwrap_err();
    assert_eq!(codes(&report), ["SBX-006"], "{report:#?}");
    assert!(!copies.join("ran.bin").exists(), "the process was started");
    assert!(report.issues[0].message.contains("before the start"));
    println!("disk estimate: {}", report.issues[0].message);

    // The free space falls under the floor while the process writes.
    let available = super::windows::free_space(&copies).unwrap();
    let limits = Limits {
        disk_floor: available - 64 * megabyte,
        ..GENEROUS
    };
    let report = question(runtime, &package, &copies, fill(256), limits).unwrap_err();
    assert_eq!(codes(&report), ["SBX-006"], "{report:#?}");
    assert!(
        report.issues[0]
            .message
            .contains("while the editing copies were written")
    );
    println!("disk floor: {}", report.issues[0].message);
    std::fs::remove_file(copies.join("fill.bin")).unwrap();

    // More bytes of copies than the declared media allow.
    let limits = Limits {
        copies_bytes: megabyte,
        ..GENEROUS
    };
    let report = question(runtime, &package, &copies, fill(8), limits).unwrap_err();
    assert_eq!(codes(&report), ["SBX-007"], "{report:#?}");
    println!("copies limit: {}", report.issues[0].message);
    // Inside all three, the same question is answered.
    let limits = Limits {
        disk_floor: megabyte,
        disk_estimate: megabyte,
        copies_bytes: 16 * megabyte,
        ..GENEROUS
    };
    let enough = json!({"fill": 8, "fillAt": copies.join("fill.bin")});
    question(runtime, &package, &copies, enough, limits).unwrap();
    std::fs::remove_dir_all(&package).unwrap();
    std::fs::remove_dir_all(&copies).unwrap();
}

/// A launcher that was killed between registering its container and removing it
/// leaves the registration. The next run removes it, and keeps the one of a
/// launcher that still runs.
fn registrations_of_dead_launchers_are_removed(runtime: &Runtime, home: &Path) {
    use super::windows::{leave_registration, naming_time, remove_registration};
    let (package, copies) = (home.join("sweep-package"), home.join("sweep-copies"));
    std::fs::create_dir(&package).unwrap();
    std::fs::create_dir(&copies).unwrap();
    // A process that has ended, and its number.
    let mut ended = std::process::Command::new("cmd.exe")
        .args(["/c", "exit"])
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    ended.wait().unwrap();
    let dead = leave_registration(ended.id(), naming_time());
    // This process's number, in a name made long before this process started: the
    // number went to another program since.
    let reused = leave_registration(std::process::id(), 1);
    // A run of this very process, as another thread or instance would hold it.
    let live = leave_registration(std::process::id(), naming_time());
    let mut left = registered_containers();
    left.sort();
    let mut all = vec![dead.clone(), reused.clone(), live.clone()];
    all.sort();
    assert_eq!(left, all);

    question(runtime, &package, &copies, json!({}), GENEROUS).unwrap();
    assert_eq!(registered_containers(), std::slice::from_ref(&live));
    remove_registration(&live);
    assert_eq!(registered_containers(), [] as [String; 0]);
    println!("sweep: removed {dead} and {reused}, kept {live}");
    std::fs::remove_dir_all(&package).unwrap();
    std::fs::remove_dir_all(&copies).unwrap();
}

/// A medium that holds more than its declaration allows is not decoded and copied
/// to its end: the process stops at the bound it was given and says so.
fn longer_media_are_not_read_to_their_end(runtime: &Runtime, work: &Path) {
    let (_package, path) = fixtures::example_package(|_, _| {});
    let admitted = read(&path, &AtomicBool::new(false), |_| {}).unwrap();
    let staged = staging::stage(&admitted, work, &AtomicBool::new(false), |_| {}).unwrap();
    let copies = staged.root().join(super::COPIES);
    std::fs::create_dir(&copies).unwrap();
    let asked = |id: &str, file: &str, copy: &str, frames: u64, samples: u64| Asked {
        id: id.into(),
        file: file.into(),
        frame_rate: Some((30, 1)),
        copy: copy.into(),
        max_frames: frames,
        max_samples: vec![samples],
    };
    let request = Request {
        package: staged.package(),
        copies: copies.clone(),
        media: vec![
            // Sixty frames where ten are allowed, 48,000 samples where 1,000 are.
            asked("clip", "media/scene-1.mp4", "m0000", 10, 0),
            asked("sound", "media/narration-1.wav", "m0001", 0, 1000),
            // Exactly as many as there are.
            asked("whole", "media/scene-3.mp4", "m0002", 60, 0),
        ],
        probe: None,
    };
    let answer = ask(&request, runtime, GENEROUS, &AtomicBool::new(false))
        .unwrap_or_else(|report| panic!("{report:#?}"));
    let [clip, sound, whole] = answer.media.as_slice() else {
        panic!("three media");
    };
    assert!(clip.measured.over_length && clip.measured.failure.is_none());
    assert_eq!(clip.measured.video[0].frames, 10);
    assert!(sound.measured.over_length && sound.measured.failure.is_none());
    assert!(sound.measured.audio[0].samples > 1000);
    assert!(clip.copies.is_empty() && sound.copies.is_empty());
    assert!(!whole.measured.over_length);
    assert_eq!(
        (whole.measured.video[0].frames, whole.copies.len()),
        (60, 1)
    );
    // Only the copy of the medium that was read to its end is there.
    let left: Vec<_> = std::fs::read_dir(&copies)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(left, ["m0002.v0.ctcopy"]);
    std::fs::remove_dir_all(&copies).unwrap();
    assert!(staged.remove().is_empty());

    // Through the whole check, a longer file under a medium's name is MED-004:
    // the clip of two and a half seconds for one of two, and four seconds of sound
    // for two.
    let longer = |change: &dyn Fn(&mut Files)| {
        let report = checked(runtime, work, |_, files| change(files)).expect_err("longer");
        let found: Vec<_> = report
            .issues
            .iter()
            .filter(|issue| issue.severity == Severity::Error)
            .map(|issue| (issue.code.clone(), issue.pointer.clone()))
            .collect();
        found
    };
    let other = |files: &Files, name: &str| {
        let found = files.iter().find(|(path, _)| path == name).unwrap();
        found.1.clone()
    };
    assert_eq!(
        longer(&|files| {
            let clip = other(files, "media/scene-2.mp4");
            replace(files, "media/scene-1.mp4", clip);
        }),
        [("MED-004".to_owned(), "/media/0".to_owned())]
    );
    assert_eq!(
        longer(&|files| replace(files, "media/narration-1.wav", wav(1, 16, 96000))),
        [("MED-004".to_owned(), "/media/3".to_owned())]
    );
}

/// Gives the example's clip (sixty frames of 512 ticks) one frame that starts three
/// quarters of a frame late, and the next one a quarter of a frame long, so that
/// every other frame, the frame count and the length stay as they were. The bytes
/// the longer table needs are taken from the user data box behind the track.
fn uneven(clip: &mut Vec<u8>) {
    let start = |name: &[u8; 4]| {
        let found = clip.windows(4).position(|window| window == name);
        found.expect("a box of the example's clip") - 4
    };
    let size = |at: usize| u32::from_be_bytes(clip[at..at + 4].try_into().unwrap());
    let (table, user) = (start(b"stts"), start(b"udta"));
    assert_eq!(
        clip[table + 12..table + 24],
        [0, 0, 0, 1, 0, 0, 0, 60, 0, 0, 2, 0]
    );
    assert_eq!((size(table), size(user)), (24, 61));
    let entries: [[u32; 2]; 4] = [[10, 512], [1, 896], [1, 128], [48, 512]];
    let grown = 8 * (entries.len() as u32 - 1);
    let parents = [b"trak", b"mdia", b"minf", b"stbl", b"stts"].map(start);
    let mut rebuilt = clip[..table + 12].to_vec();
    for parent in parents {
        rebuilt[parent..parent + 4].copy_from_slice(&(size(parent) + grown).to_be_bytes());
    }
    rebuilt.extend((entries.len() as u32).to_be_bytes());
    for [count, ticks] in entries {
        rebuilt.extend(count.to_be_bytes());
        rebuilt.extend(ticks.to_be_bytes());
    }
    rebuilt.extend(&clip[table + 24..user]);
    let padding = size(user) - grown;
    rebuilt.extend(padding.to_be_bytes());
    rebuilt.extend(b"free");
    rebuilt.resize(rebuilt.len() + padding as usize - 8, 0);
    rebuilt.extend(&clip[user + 61..]);
    assert_eq!(rebuilt.len(), clip.len());
    *clip = rebuilt;
}

/// The copy of a clip runs at the declared constant rate. A clip with a frame more
/// than half a frame from its place at that rate would be re-timed, and is refused
/// as what the profile cannot show exactly; the package itself is valid.
fn unevenly_spaced_frames_are_refused(runtime: &Runtime, work: &Path) {
    let report = checked(runtime, work, |_, files| {
        let clip = &mut files
            .iter_mut()
            .find(|(path, _)| path == "media/scene-1.mp4")
            .unwrap()
            .1;
        uneven(clip);
    })
    .expect_err("an uneven clip");
    assert!(report.valid && !report.accepted, "{report:#?}");
    let said: Vec<_> = report
        .issues
        .iter()
        .filter(|issue| issue.severity != Severity::Info)
        .map(|issue| (issue.code.as_str(), issue.pointer.as_str(), &issue.severity))
        .collect();
    assert_eq!(
        said,
        [("PRF-002", "/media/0", &Severity::Refusal)],
        "{report:#?}"
    );
    println!("uneven frames: {}", report.issues[0].message);
}

/// The FFmpeg program of the SDK the tests are built with, or the first one on
/// PATH: the colour evidence needs clips that are made on purpose.
pub(in crate::scene_package::project) fn ffmpeg() -> PathBuf {
    let sdk = std::env::var_os("FFMPEG_DIR").map(|sdk| PathBuf::from(sdk).join("bin"));
    let path = std::env::var_os("PATH").unwrap_or_default();
    sdk.into_iter()
        .chain(std::env::split_paths(&path))
        .map(|directory| directory.join("ffmpeg.exe"))
        .find(|program| program.is_file())
        .expect("the FFmpeg program of the SDK (FFMPEG_DIR) or one on PATH")
}

/// A clip of three stripes that rise from black to pure red, green and blue, six
/// frames long, made by
/// the FFmpeg program: converted to YUV with the BT.709
/// matrix in limited range, and either saying so or saying nothing about colour.
fn stripes(directory: &Path, name: &str, size: (u32, u32), described: bool) -> PathBuf {
    let path = directory.join(name);
    let colour = if described { "bt709" } else { "unknown" };
    let range = if described { "tv" } else { "unknown" };
    let filter = format!(
        "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p,setparams=colorspace={colour}:color_primaries={colour}:color_trc={colour}:range={range}"
    );
    let done = std::process::Command::new(ffmpeg())
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
        ])
        .arg(format!("rgbtestsrc=size={}x{}:rate=30", size.0, size.1))
        .args([
            "-frames:v",
            "6",
            "-vf",
            &filter,
            "-c:v",
            "libx264",
            "-crf",
            "4",
        ])
        .arg(&path)
        .status()
        .expect("the FFmpeg program starts");
    assert!(done.success(), "{name}");
    path
}

/// The first picture of a video file as the editor's decoder hands it out.
fn first_picture(path: &Path) -> ct_media::VideoFrame {
    let mut decoder = ct_media::VideoDecoder::open(path, None).unwrap();
    decoder.next_frame().unwrap().expect("a picture")
}

/// The whole chain of a clip's colour: the confined process converts the source
/// to RGB, writes the copy from it, and the editor converts the copy to RGB again.
/// What the editor then has must be the source's picture read as BT.709, also when
/// the clip is small and says nothing about its colour.
fn colour_of_a_copy_is_the_colour_of_its_source(runtime: &Runtime, home: &Path) {
    let (package, copies) = (home.join("colour-package"), home.join("colour-copies"));
    std::fs::create_dir(&package).unwrap();
    std::fs::create_dir(&copies).unwrap();
    let clips = [
        ("small-plain.mp4", (160, 90), false),
        ("small-described.mp4", (160, 90), true),
        ("large-plain.mp4", (1280, 720), false),
        ("large-described.mp4", (1280, 720), true),
    ];
    let media = clips
        .iter()
        .enumerate()
        .map(|(index, (name, size, described))| {
            let source = stripes(&package, name, *size, *described);
            // The clip says about its colour what it was made to say.
            let layout = ct_media::stream_layout(&source).unwrap();
            let said = &layout.video[0];
            let code = if *described { 1 } else { 2 };
            assert_eq!(
                (said.matrix, said.primaries, said.transfer),
                (code, code, code),
                "{name}"
            );
            Asked {
                id: (*name).into(),
                file: (*name).into(),
                frame_rate: Some((30, 1)),
                copy: format!("m{index:04}"),
                max_frames: UNBOUNDED,
                max_samples: Vec::new(),
            }
        })
        .collect();
    let request = Request {
        package: package.clone(),
        copies: copies.clone(),
        media,
        probe: None,
    };
    let answer = ask(&request, runtime, GENEROUS, &AtomicBool::new(false))
        .unwrap_or_else(|report| panic!("{report:#?}"));
    let mut largest = 0u8;
    for ((name, size, _), answered) in clips.iter().zip(&answer.media) {
        assert!(
            answered.measured.failure.is_none(),
            "{name}: {:?}",
            answered.measured
        );
        let copy = copies.join(&answered.copies[0].file);
        // The copy says how it was written: BT.709 in limited range.
        let layout = ct_media::stream_layout(&copy).unwrap();
        let said = &layout.video[0];
        assert_eq!(
            (said.matrix, said.primaries, said.transfer),
            (1, 1, 1),
            "{name}"
        );
        // The source as BT.709, and the copy as the editor reads any file.
        let source = ct_media::with_bt709(|| first_picture(&package.join(name)));
        let read = first_picture(&copy);
        assert_eq!((read.width, read.height), *size);
        assert_eq!((source.width, source.height), *size);
        let (width, height) = (size.0 as usize, size.1 as usize);
        let pixel = |picture: &ct_media::VideoFrame, x: usize, y: usize| {
            let at = (y * width + x) * 4;
            [picture.rgba[at], picture.rgba[at + 1], picture.rgba[at + 2]]
        };
        // Each stripe rises from black to its pure colour; half way across it is
        // half that colour and nothing of the others. Read with the BT.601 matrix,
        // the red would be eleven short and the green twenty-two over.
        for stripe in 0..3 {
            let found = pixel(&source, width / 2, height * (2 * stripe + 1) / 6);
            for (channel, value) in found.iter().enumerate() {
                let expected = if channel == stripe { 128u8 } else { 0 };
                assert!(
                    value.abs_diff(expected) <= 8,
                    "{name}: stripe {stripe} is {found:?}"
                );
            }
        }
        // Every pixel of the copy against the source. Where two stripes meet, the
        // second 4:2:0 conversion smears the colour of one line pair into the next;
        // those lines are measured apart.
        let (mut inside, mut edges) = (0u8, 0u8);
        for y in 0..height {
            let edge = [height / 3, 2 * height / 3]
                .iter()
                .any(|boundary| y.abs_diff(*boundary) <= 3);
            for x in 0..width {
                let (a, b) = (pixel(&source, x, y), pixel(&read, x, y));
                let off = a.iter().zip(&b).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
                if edge {
                    edges = edges.max(off);
                } else {
                    inside = inside.max(off);
                }
            }
        }
        println!(
            "colour: {name} differs by at most {inside} per channel, {edges} on the lines where stripes meet"
        );
        // Two matrix conversions and two chroma resamplings each round; four was
        // the most that was measured.
        assert!(inside <= 5, "{name}: {inside}");
        largest = largest.max(inside);
    }
    println!("colour: largest difference {largest}");
    std::fs::remove_dir_all(&package).unwrap();
    std::fs::remove_dir_all(&copies).unwrap();
}

/// An AAC stream decodes to more samples than its file presents: the encoder fills
/// its last frame, and the container's edit list says where the sound ends. Two
/// seconds of a tone at 48 kHz, made by the FFmpeg program, decode to 96,256
/// sample frames; the file presents 96,000, and that is what is measured, judged
/// against a declared two seconds, and copied.
fn sound_in_mp4_is_as_long_as_its_container_presents(runtime: &Runtime, work: &Path) {
    let tone = work.parent().unwrap().join("tone.m4a");
    let made = std::process::Command::new(ffmpeg())
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
        ])
        .args([
            "sine=frequency=440:sample_rate=48000",
            "-t",
            "2",
            "-c:a",
            "aac",
            "-ac",
            "1",
        ])
        .arg(&tone)
        .status()
        .expect("the FFmpeg program starts");
    assert!(made.success());
    let bytes = std::fs::read(&tone).unwrap();
    std::fs::remove_file(&tone).unwrap();
    let second = 705_600_000u64;
    let (checked, staged, _) = checked(runtime, work, |manifest, files| {
        // The music of the example becomes this tone: two seconds, mono, 48 kHz.
        replace(files, "media/music.wav", bytes);
        let medium = &mut manifest["media"][5];
        medium["sampleRate"] = json!(48000);
        medium["duration"] = json!(2 * second);
        manifest["timeline"]["tracks"][2]["items"][0]["duration"] = json!(2 * second);
    })
    .unwrap_or_else(|report| panic!("{report:#?}"));
    let music = &checked.media[5];
    assert_eq!(music.measured.audio[0].codec, "aac");
    assert_eq!(music.measured.audio[0].samples, 96_000);
    assert_eq!(music.copies[0].units, 96_000);
    // The copy holds exactly these: four bytes a sample, one channel.
    let copy = checked.copies.join(&music.copies[0].file);
    let held: u64 = ct_media::stream_extents(&copy)
        .unwrap()
        .iter()
        .map(|e| e.bytes)
        .sum();
    assert_eq!(held, 96_000 * 4);
    println!("aac: 96,000 sample frames measured and copied of a tone that decodes to 96,256");
    std::fs::remove_dir_all(&checked.copies).unwrap();
    assert!(staged.remove().is_empty());
}

/// The containers of this launcher that Windows has a profile folder for.
fn registered_containers() -> Vec<String> {
    let packages = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join("Packages");
    let Ok(entries) = std::fs::read_dir(packages) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("scene-package-media."))
        .collect()
}

/// A playlist under a medium's name and a clip whose track data is in another
/// file are reported from this process's own reading of their first bytes and box
/// structure. No demuxer is created for either, so nothing they name is opened.
fn refused_files_never_reach_a_demuxer(runtime: &Runtime, work: &Path) {
    let (_package, path) = fixtures::example_package(|_, files| {
        // The playlist names a staged file the process could read.
        replace(
            files,
            "media/narration-1.wav",
            b"#EXTM3U\n#EXTINF:2,\nscene-1.mp4\n".to_vec(),
        );
        let clip = &mut files
            .iter_mut()
            .find(|(path, _)| path == "media/scene-2.mp4")
            .unwrap()
            .1;
        let entry = clip
            .windows(4)
            .position(|window| window == b"url ")
            .unwrap();
        clip[entry + 7] = 0;
    });
    let admitted = read(&path, &AtomicBool::new(false), |_| {}).unwrap();
    let staged = staging::stage(&admitted, work, &AtomicBool::new(false), |_| {}).unwrap();
    let copies = staged.root().join(super::COPIES);
    std::fs::create_dir(&copies).unwrap();
    let asked = |id: &str, file: &str, copy: &str| Asked {
        id: id.into(),
        file: file.into(),
        frame_rate: Some((30, 1)),
        copy: copy.into(),
        max_frames: UNBOUNDED,
        max_samples: vec![UNBOUNDED],
    };
    let request = Request {
        package: staged.package(),
        copies: copies.clone(),
        media: vec![
            asked("playlist", "media/narration-1.wav", "m0000"),
            asked("external", "media/scene-2.mp4", "m0001"),
            asked("sound", "media/narration-2.wav", "m0002"),
        ],
        probe: None,
    };
    let answer = ask(&request, runtime, GENEROUS, &AtomicBool::new(false))
        .unwrap_or_else(|report| panic!("{report:#?}"));
    let unopened = |container, external_reference| Measured {
        container,
        external_reference,
        failure: None,
        over_length: false,
        streams: 0,
        video: Vec::new(),
        audio: Vec::new(),
    };
    assert_eq!(answer.media[0].measured, unopened(Container::Other, false));
    assert_eq!(
        answer.media[1].measured,
        unopened(Container::IsoMedia, true)
    );
    assert!(answer.media[0].copies.is_empty() && answer.media[1].copies.is_empty());
    // The third medium of the same request was opened, decoded and copied.
    assert_eq!(answer.media[2].measured.streams, 1);
    assert_eq!(answer.media[2].copies.len(), 1);
    assert_eq!(std::fs::read_dir(&copies).unwrap().count(), 1);
    std::fs::remove_dir_all(&copies).unwrap();
    assert!(staged.remove().is_empty());
}

/// The cost of the check and the copies, measured once for the report of this
/// step: the example package, and the media file `CT_SCENE_MEDIA_CLIP` names. With
/// `CT_SCENE_MEDIA_CLI` the console binary it names is the confined process, as in
/// an installation; otherwise this test binary is.
#[test]
#[ignore = "a measurement, run by hand"]
fn confined_media_check_measurement() {
    let home = tempfile::tempdir().unwrap();
    let work = home.path().join("work");
    std::fs::create_dir(&work).unwrap();
    let cache = home.path().join("runtime");
    let started = Instant::now();
    let runtime = match std::env::var_os("CT_SCENE_MEDIA_CLI") {
        Some(console) => super::runtime::prepare(
            Path::new(&console),
            &libraries(),
            &cache,
            vec![super::SUBCOMMAND.into()],
        )
        .unwrap_or_else(|report| panic!("{report:#?}")),
        None => runtime(&cache),
    };
    let size = |directory: &Path| -> u64 {
        let entries = std::fs::read_dir(directory).unwrap().flatten();
        entries.map(|entry| entry.metadata().unwrap().len()).sum()
    };
    println!(
        "runtime: {} bytes copied in {:.2} s ({})",
        size(&runtime.directory),
        started.elapsed().as_secs_f64(),
        runtime.executable.file_name().unwrap().to_string_lossy()
    );

    let started = Instant::now();
    let (checked, staged, manifest) =
        checked(&runtime, &work, |_, _| {}).unwrap_or_else(|report| panic!("{report:#?}"));
    println!(
        "example: admission, staging, check and copies in {:.2} s; {} bytes of media, {} bytes of copies",
        started.elapsed().as_secs_f64(),
        manifest.files.iter().map(|file| file.bytes).sum::<u64>(),
        size(&checked.copies)
    );
    std::fs::remove_dir_all(&checked.copies).unwrap();
    let limits = Limits::of(&manifest);
    let copies = staged.root().join(super::COPIES);
    let started = Instant::now();
    check(
        &staged,
        &manifest,
        &runtime,
        limits,
        &AtomicBool::new(false),
    )
    .unwrap_or_else(|report| panic!("{report:#?}"));
    println!(
        "example: check and copies alone in {:.2} s",
        started.elapsed().as_secs_f64()
    );
    std::fs::remove_dir_all(&copies).unwrap();
    assert!(staged.remove().is_empty());

    let Some(clip) = std::env::var_os("CT_SCENE_MEDIA_CLIP") else {
        return;
    };
    let (package, copies) = (home.path().join("clip"), home.path().join("clip-copies"));
    std::fs::create_dir(&package).unwrap();
    std::fs::create_dir(&copies).unwrap();
    std::fs::copy(&clip, package.join("clip.mp4")).unwrap();
    let info = ct_media::probe(Path::new(&clip)).unwrap();
    let rate = info.video.first().and_then(|video| video.frame_rate);
    let request = Request {
        package: package.clone(),
        copies: copies.clone(),
        media: vec![Asked {
            id: "clip".into(),
            file: "clip.mp4".into(),
            frame_rate: rate.map(|rate| (rate.num, rate.den)),
            copy: "m0000".into(),
            max_frames: UNBOUNDED,
            max_samples: vec![UNBOUNDED; 8],
        }],
        probe: None,
    };
    let limits = Limits {
        memory_bytes: super::MEMORY_LIMIT,
        wall_time: Duration::from_secs(1800),
        ..GENEROUS
    };
    let started = Instant::now();
    let answer = ask(&request, &runtime, limits, &AtomicBool::new(false))
        .unwrap_or_else(|report| panic!("{report:#?}"));
    let elapsed = started.elapsed().as_secs_f64();
    println!("clip: {:?}", answer.media[0].measured);
    println!(
        "clip: check and copy in {elapsed:.2} s; {} bytes of media, {} bytes of copies",
        std::fs::metadata(&clip).unwrap().len(),
        size(&copies)
    );
    for copy in &answer.media[0].copies {
        let info = ct_media::probe(&copies.join(&copy.file)).unwrap();
        let picture = info
            .video
            .first()
            .map(|video| (&video.codec, &video.pixel_format));
        let sound = info
            .audio
            .first()
            .map(|audio| (&audio.codec, audio.sample_rate));
        println!(
            "clip: copy {} holds {} units: {picture:?} {sound:?}",
            copy.file, copy.units
        );
    }
    assert_eq!(registered_containers(), [] as [String; 0]);
    home.close().expect("the test's directory is removed");
}

fn valid_example_passes_with_its_copies(runtime: &Runtime, work: &Path) {
    let started = Instant::now();
    let (checked, staged, manifest) =
        checked(runtime, work, |_, _| {}).unwrap_or_else(|report| panic!("{report:#?}"));
    println!(
        "example: check and copies in {:.2} s",
        started.elapsed().as_secs_f64()
    );
    // Nothing to refuse and nothing to warn about, as the reference finds.
    assert!(checked.report.valid);
    let said = &checked.report.issues;
    assert!(
        said.iter().all(|issue| issue.severity == Severity::Info),
        "{said:#?}"
    );
    assert_eq!(checked.media.len(), 7);
    let mut bytes = 0;
    for (medium, found) in manifest.media.iter().zip(&checked.media) {
        assert_eq!(found.id, medium.id);
        let [copy] = found.copies.as_slice() else {
            panic!("one copy of {}: {:?}", medium.id, found.copies);
        };
        let file = checked.copies.join(&copy.file);
        bytes += std::fs::metadata(&file).unwrap().len();
        // The file is the editor's now, without the label of the process that
        // wrote it.
        assert!(!super::windows::labelled(&file).unwrap(), "{}", copy.file);
        // The copy is what the editor reads: opened here with the editor's own code.
        let info = ct_media::probe(&file).unwrap();
        let flicks = medium.duration.ticks() as i128;
        match &medium.format {
            Format::Video {
                width,
                height,
                frame_rate,
                ..
            } => {
                let frames =
                    flicks * i128::from(frame_rate.num) / i128::from(frame_rate.den) / 705_600_000;
                assert_eq!(i128::from(copy.units), frames, "{}", medium.id);
                assert!(copy.video && copy.file.ends_with(".v0.ctcopy"));
                assert_eq!(info.video[0].codec, "ffv1");
                assert_eq!(
                    (info.video[0].width, info.video[0].height),
                    (*width, *height)
                );
                assert_eq!(found.measured.video[0].codec, "h264");
                let mut decoder = ct_media::VideoDecoder::open(&file, None).unwrap();
                let mut decoded = 0;
                while decoder.next_frame().unwrap().is_some() {
                    decoded += 1;
                }
                assert_eq!(decoded, frames, "{}", medium.id);
            }
            Format::Audio(format) => {
                let samples = flicks * i128::from(format.sample_rate) / 705_600_000;
                assert_eq!(i128::from(copy.units), samples, "{}", medium.id);
                assert!(!copy.video && copy.file.ends_with(".a0.ctcopy"));
                assert_eq!(info.audio[0].codec, "pcm_f32le");
                assert_eq!(info.audio[0].sample_rate, format.sample_rate);
                assert_eq!(found.measured.audio[0].codec, "pcm_s16le");
            }
        }
    }
    println!(
        "example: {bytes} bytes of copies for {} bytes of media",
        manifest.files.iter().map(|f| f.bytes).sum::<u64>()
    );
    assert_eq!(std::fs::read_dir(&checked.copies).unwrap().count(), 7);
    // The copies are the application's now; this test removes them with the rest.
    std::fs::remove_dir_all(&checked.copies).unwrap();
    assert!(staged.remove().is_empty());
}

fn container_reads_and_writes_only_its_directories(runtime: &Runtime, home: &Path) {
    let package = home.join("probe-package");
    let copies = home.join("probe-copies");
    std::fs::create_dir(&package).unwrap();
    std::fs::create_dir(&copies).unwrap();
    std::fs::write(package.join("inside.txt"), b"staged").unwrap();
    // One file beside the staging directories, one in the user's own profile.
    let beside = home.join("beside.txt");
    std::fs::write(&beside, b"private").unwrap();
    let profile = PathBuf::from(std::env::var_os("USERPROFILE").unwrap());
    let mut in_profile = tempfile::Builder::new()
        .prefix("scene-package-probe-")
        .tempfile_in(&profile)
        .unwrap();
    in_profile.write_all(b"private").unwrap();
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    // The listener is reachable from an ordinary process.
    drop(std::net::TcpStream::connect(("127.0.0.1", port)).unwrap());
    listener.accept().unwrap();
    listener.set_nonblocking(true).unwrap();

    let answer = question(
        runtime,
        &package,
        &copies,
        json!({
            "read": [package.join("inside.txt"), beside, in_profile.path(), package],
            "write": [copies.join("copy.bin"), home.join("outside.bin"), package.join("staged.bin"), profile.join("scene-package-probe-written.bin")],
            "connect": port,
            "spawn": true,
        }),
        GENEROUS,
    )
    .unwrap_or_else(|report| panic!("{report:#?}"));
    let said = |name: &str| -> Vec<String> {
        answer[name]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry.as_str().unwrap().to_owned())
            .collect()
    };
    let (read, write) = (said("read"), said("write"));
    assert_eq!(read[0], "done", "the staged file is readable");
    assert!(
        read[1].starts_with("refused"),
        "beside staging: {}",
        read[1]
    );
    assert!(
        read[2].starts_with("refused"),
        "in the profile: {}",
        read[2]
    );
    assert_eq!(write[0], "done", "the copies directory is writable");
    assert!(
        write[1].starts_with("refused"),
        "beside the copies: {}",
        write[1]
    );
    assert!(
        write[2].starts_with("refused"),
        "into the staged package: {}",
        write[2]
    );
    assert!(
        write[3].starts_with("refused"),
        "into the profile: {}",
        write[3]
    );
    assert!(
        answer["connect"].as_str().unwrap().starts_with("refused"),
        "{}",
        answer["connect"]
    );
    // A second process is more than the job allows.
    let spawn = answer["spawn"].as_str().unwrap();
    assert!(spawn.starts_with("refused"), "{spawn}");
    println!("probe: spawn {spawn:?}");
    // Nothing arrived at the listener either.
    let arrived = listener.accept();
    assert!(
        matches!(&arrived, Err(error) if error.kind() == std::io::ErrorKind::WouldBlock),
        "{arrived:?}"
    );
    assert!(copies.join("copy.bin").is_file());
    assert!(!home.join("outside.bin").exists() && !package.join("staged.bin").exists());
    assert!(!profile.join("scene-package-probe-written.bin").exists());
    println!(
        "probe: read {read:?}\nprobe: write {write:?}\nprobe: connect {}",
        answer["connect"]
    );
    // The rules of the run are gone: the same directories again, another container.
    std::fs::remove_dir_all(&package).unwrap();
    std::fs::remove_dir_all(&copies).unwrap();
}

fn limits_end_the_process(runtime: &Runtime, home: &Path) {
    let (package, copies) = (home.join("limit-package"), home.join("limit-copies"));
    std::fs::create_dir(&package).unwrap();
    std::fs::create_dir(&copies).unwrap();
    let small = Limits {
        memory_bytes: 512 * 1024 * 1024,
        ..GENEROUS
    };
    let report =
        question(runtime, &package, &copies, json!({"allocate": 4096}), small).unwrap_err();
    assert_eq!(codes(&report), ["SBX-002"], "{report:#?}");
    println!("memory limit: {}", report.issues[0].message);
    // The same allocation inside the limit is answered.
    question(runtime, &package, &copies, json!({"allocate": 64}), small).unwrap();

    let short = Limits {
        wall_time: Duration::from_secs(2),
        ..GENEROUS
    };
    let started = Instant::now();
    let report = question(runtime, &package, &copies, json!({"spin": true}), short).unwrap_err();
    assert_eq!(codes(&report), ["SBX-003"], "{report:#?}");
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    println!("time limit: {}", report.issues[0].message);

    // Cancelling ends the process as well.
    let cancel = AtomicBool::new(true);
    let request = Request {
        package: package.clone(),
        copies: copies.clone(),
        media: Vec::new(),
        probe: Some(json!({"spin": true})),
    };
    let report = ask(&request, runtime, GENEROUS, &cancel).unwrap_err();
    assert_eq!(report.issues[0].code, "CANCELLED");
    std::fs::remove_dir_all(&package).unwrap();
    std::fs::remove_dir_all(&copies).unwrap();
}

fn launcher_refusals_are_errors(runtime: &Runtime, home: &Path) {
    let (package, copies) = (home.join("fault-package"), home.join("fault-copies"));
    std::fs::create_dir(&package).unwrap();
    std::fs::create_dir(&copies).unwrap();
    // The probe would leave a file in the copies directory if it ever ran.
    let marker = json!({"write": [copies.join("ran.bin")]});
    for fault in [Fault::Container, Fault::Job] {
        FAULT.with(|cell| cell.set(Some(fault)));
        let report = question(runtime, &package, &copies, marker.clone(), GENEROUS);
        FAULT.with(|cell| cell.set(None));
        let report = report.unwrap_err();
        assert_eq!(codes(&report), ["SBX-001"], "{fault:?}: {report:#?}");
        assert!(
            !copies.join("ran.bin").exists(),
            "{fault:?}: the process ran unconfined"
        );
        println!("{fault:?}: {}", report.issues[0].message);
    }
    // A runtime that is not there is the same kind of error.
    let mut missing = runtime.clone();
    missing.executable = home.join("no-such-program.exe");
    let report = question(&missing, &package, &copies, marker.clone(), GENEROUS).unwrap_err();
    assert_eq!(codes(&report), ["SBX-001"]);
    // Without a fault the same question is answered.
    question(runtime, &package, &copies, marker, GENEROUS).unwrap();
    assert!(copies.join("ran.bin").is_file());
    std::fs::remove_dir_all(&package).unwrap();
    std::fs::remove_dir_all(&copies).unwrap();
}

fn media_that_break_a_rule_fail_with_its_code(runtime: &Runtime, work: &Path) {
    let failed = |change: &dyn Fn(&mut Value, &mut Files)| {
        let report = checked(runtime, work, change).expect_err("the check fails");
        let found: Vec<_> = report
            .issues
            .iter()
            .filter(|issue| issue.severity == Severity::Error)
            .map(|issue| (issue.code.clone(), issue.pointer.clone()))
            .collect();
        found
    };
    let one = |code: &str, at: &str| vec![(code.to_owned(), at.to_owned())];
    // A playlist under a clip's name and under a narration's name: not opened by
    // any demuxer, since the first bytes are no MP4 and no WAV.
    let secret = work.parent().unwrap().join("beside.txt");
    let playlist = format!("#EXTM3U\n#EXTINF:2,\nfile:///{}\n", secret.display()).into_bytes();
    assert_eq!(
        failed(&|_, files| replace(files, "media/scene-1.mp4", playlist.clone())),
        one("MED-001", "/media/0")
    );
    assert_eq!(
        failed(&|_, files| replace(files, "media/narration-1.wav", playlist.clone())),
        one("MED-001", "/media/3")
    );
    // A track whose data reference is not marked as inside the file.
    assert_eq!(
        failed(&|_, files| {
            let clip = &mut files
                .iter_mut()
                .find(|(path, _)| path == "media/scene-2.mp4")
                .unwrap()
                .1;
            let entry = clip
                .windows(4)
                .position(|window| window == b"url ")
                .expect("a data reference");
            assert_eq!(clip[entry + 7], 1, "the example's clip is self-contained");
            clip[entry + 7] = 0;
        }),
        one("MED-007", "/media/1")
    );
    // Clips of another size than the manifest and its canvas say.
    assert_eq!(
        failed(&|manifest, _| {
            manifest["canvas"]["width"] = json!(320);
            manifest["canvas"]["height"] = json!(180);
            for medium in manifest["media"].as_array_mut().unwrap().iter_mut().take(3) {
                medium["width"] = json!(320);
                medium["height"] = json!(180);
            }
        }),
        vec![
            ("MED-002".to_owned(), "/media/0".to_owned()),
            ("MED-002".to_owned(), "/media/1".to_owned()),
            ("MED-002".to_owned(), "/media/2".to_owned())
        ]
    );
    // A clip that is half a second shorter than declared, and one cut off in its
    // data: either way its last frame is not where the manifest says.
    assert_eq!(
        failed(&|manifest, _| manifest["media"][2]["duration"] = json!(705_600_000u64 * 5 / 2)),
        one("MED-004", "/media/2")
    );
    // Float samples in a WAV file, and a WAV file of half the declared length.
    assert_eq!(
        failed(&|_, files| replace(files, "media/narration-1.wav", wav(3, 32, 48000))),
        one("MED-006", "/media/3")
    );
    assert_eq!(
        failed(&|_, files| replace(files, "media/narration-1.wav", wav(1, 16, 24000))),
        one("MED-004", "/media/3")
    );
    // Another rate than declared.
    assert_eq!(
        failed(&|manifest, _| manifest["media"][3]["sampleRate"] = json!(48000)),
        one("MED-005", "/media/3")
    );
    // A clip that ends in the middle of its data.
    let truncated = failed(&|_, files| {
        let clip = &mut files
            .iter_mut()
            .find(|(path, _)| path == "media/scene-1.mp4")
            .unwrap()
            .1;
        clip.truncate(clip.len() / 2);
    });
    assert_eq!(truncated.len(), 1, "{truncated:?}");
    assert!(
        ["MED-004", "MED-012"].contains(&truncated[0].0.as_str()) && truncated[0].1 == "/media/0",
        "{truncated:?}"
    );
}

/// The format repository's own media negatives, where a checkout is named: their
/// offending files in place of the example's first narration or last clip.
fn format_examples_fail_with_their_codes(runtime: &Runtime, work: &Path) {
    let Some(checkout) = std::env::var_os("CT_SCENE_PACKAGE_SPEC") else {
        return;
    };
    let expected: Value = serde_json::from_slice(
        &std::fs::read(Path::new(&checkout).join("examples/expected.json")).unwrap(),
    )
    .unwrap();
    let payload = |package: &str, file: &str| {
        let bytes =
            std::fs::read(Path::new(&checkout).join("examples/packages").join(package)).unwrap();
        let files = fixtures::payloads(&bytes);
        files
            .into_iter()
            .find(|(name, _)| name == file)
            .expect("the example's file")
            .1
    };
    for (package, file, target, code, at) in [
        (
            "bad-disguised-playlist.scenepkg",
            "media/narration-01.wav",
            "media/narration-1.wav",
            "MED-001",
            "/media/3",
        ),
        (
            "bad-wav-float.scenepkg",
            "media/narration-01.wav",
            "media/narration-1.wav",
            "MED-006",
            "/media/3",
        ),
        (
            "bad-wav-duration.scenepkg",
            "media/narration-01.wav",
            "media/narration-1.wav",
            "MED-004",
            "/media/3",
        ),
        (
            "bad-external-data-reference.scenepkg",
            "media/recording.mp4",
            "media/scene-3.mp4",
            "MED-007",
            "/media/2",
        ),
    ] {
        let bytes = payload(package, file);
        let report =
            checked(runtime, work, |_, files| replace(files, target, bytes)).expect_err(package);
        let found: Vec<_> = report
            .issues
            .iter()
            .filter(|issue| issue.severity == Severity::Error)
            .map(|issue| (issue.code.as_str(), issue.pointer.as_str()))
            .collect();
        assert_eq!(found, [(code, at)], "{package}");
        // The code is the one the format expects of its own example.
        assert_eq!(
            expected[format!("packages/{package}")]["errors"],
            json!([code])
        );
        println!("{package}: {code} {}", report.issues[0].message);
    }
}
