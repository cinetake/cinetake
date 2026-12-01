//! The media check and the editing copies, in a confined process (spec 13.2).
//!
//! Package media are decoded in one place only: a separate process that can read
//! the staged package, write one output directory, and nothing else. It measures
//! every medium, decodes every stream to its end and writes the editor's own
//! editing copies. Those copies are what the editor opens afterwards; the process
//! that runs the editor never opens a byte the package brought.
//!
//! There is no unconfined way through this module. If the container, the job, an
//! access rule or the launch is refused, the check fails with that reason.

use super::{
    Format, Issue, Manifest, Report,
    media::{self, Measured},
    staging::Staged,
};
use crate::scene_package::reader::json;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap, ffi::OsString, fs, path::PathBuf, sync::atomic::AtomicBool,
    time::Duration,
};

mod boxes;
pub mod child;
#[cfg(windows)]
mod runtime;
// The evidence starts real confined processes, which exist on Windows only.
#[cfg(all(test, windows))]
mod tests;
/// For the tests of the steps after the check: this test binary as the confined
/// process, and a refusal by Windows on demand.
#[cfg(all(test, windows))]
pub(super) use tests::{
    Fault, console as test_console, ffmpeg as test_ffmpeg, runtime as test_runtime, with_fault,
};
#[cfg(windows)]
mod windows;
/// For the evidence of what a run leaves on the files it made.
#[cfg(all(test, windows))]
pub(super) use windows::{labelled as test_labelled, modify_only as test_modify_only, rules_of};

/// The directory inside a staging root that receives the editing copies.
pub const COPIES: &str = "copies";
/// The environment variable that tells the confined process where its answer goes.
const RESULT_HANDLE: &str = "CT_SCENE_MEDIA_RESULT";
/// The console binary's hidden subcommand that runs the confined process.
pub const SUBCOMMAND: &str = "--scene-package-media";
/// A request or an answer is a small JSON text; this bounds what either side reads.
const MESSAGE_LIMIT: usize = 4 * 1024 * 1024;

/// Committed memory of the confined process. One picture of the format's largest
/// size (40 megapixels) is 160 MB as RGBA; a decoder keeps up to sixteen reference
/// pictures of 60 MB each, and the converter and the lossless encoder hold a few
/// more, so 4 GiB lets the largest valid clip through and stops a runaway.
pub const MEMORY_LIMIT: u64 = 4 * 1024 * 1024 * 1024;
/// Wall time the check may take whatever the package holds: starting the process,
/// loading its libraries and opening every file.
pub const TIME_BASE: Duration = Duration::from_secs(120);
/// The slowest pace of picture work that is still waited for, in declared pixels
/// per second of wall time. Decoding 1080p H.264 and writing its lossless copy ran
/// at 46 (grainy) to 115 (clean) megapixels per second where this was measured; two
/// leaves a slow machine and a slow disk more than twenty times as long.
pub const PIXELS_PER_SECOND: u64 = 2_000_000;
/// The slowest pace of sound work that is still waited for, in declared seconds of
/// sound per second of wall time. Decoding and copying sound runs hundreds of times
/// faster than it plays; twenty covers a day of sound in little more than an hour.
pub const SOUND_SECONDS_PER_SECOND: u64 = 20;
/// Free space the import leaves on the volume that receives the copies. Windows
/// and the programs beside the editor write there too; two gigabytes keep them
/// working while a large copy grows.
pub const DISK_FLOOR: u64 = 2 * 1024 * 1024 * 1024;
/// The part of the raw 8-bit 4:2:0 picture size the copies are expected to need,
/// as its divisor. Lossless copies of 1080p clips took 4 % (clean) to 48 % (grainy)
/// of that size where this was measured. One half is asked for before the start, so
/// that an import that begins is not ended for space unless its pictures are
/// noisier than the grainiest clip measured; the price is that clean material is
/// refused on a disk it would have fitted on, with both numbers in the message.
pub const COPY_ESTIMATE_DIVISOR: u64 = 2;
/// What the copies may take beyond their raw content, for the structure of their
/// containers: this part of the content, and a megabyte per file.
const COPY_ALLOWANCE_DIVISOR: u128 = 64;
const COPY_ALLOWANCE_PER_FILE: u128 = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub memory_bytes: u64,
    pub wall_time: Duration,
    /// Free space that must remain on the volume of the copies, before the process
    /// starts and while it runs.
    pub disk_floor: u64,
    /// What the copies are expected to need. With the floor, this is what must be
    /// free before the process starts.
    pub disk_estimate: u64,
    /// The most the copies directory may hold: the raw size of the declared media
    /// and a small allowance for their containers. Lossless copies cannot need more.
    pub copies_bytes: u64,
}

impl Limits {
    /// The limits for a manifest: the memory constant, and a time that grows with
    /// the work its media declare, the pixels of every frame and the seconds of
    /// every sound stream.
    pub fn of(manifest: &Manifest) -> Self {
        const FLICKS: u128 = 705_600_000;
        let (mut pixels, mut sound) = (0u128, 0u128);
        for medium in &manifest.media {
            let flicks = u128::try_from(medium.duration.ticks()).unwrap_or(0);
            match &medium.format {
                Format::Video {
                    width,
                    height,
                    frame_rate,
                    audio_streams,
                } => {
                    let rate = (
                        u128::from(frame_rate.num),
                        u128::from(frame_rate.den.max(1)),
                    );
                    let frames = flicks * rate.0 / (rate.1 * FLICKS) + 1;
                    pixels += frames * u128::from(*width) * u128::from(*height);
                    sound += flicks * audio_streams.len() as u128;
                }
                Format::Audio(_) => sound += flicks,
            }
        }
        let seconds = pixels / u128::from(PIXELS_PER_SECOND)
            + sound / (FLICKS * u128::from(SOUND_SECONDS_PER_SECOND))
            + 1;
        // The copies: 8-bit 4:2:0 pictures and 32-bit samples, as many of each as
        // the declaration allows.
        let (mut pictures, mut samples, mut files) = (0u128, 0u128, 0u128);
        for medium in &manifest.media {
            let bounds = media::bounds(medium);
            match &medium.format {
                Format::Video {
                    width,
                    height,
                    audio_streams,
                    ..
                } => {
                    let frame = u128::from(*width) * u128::from(*height) * 3 / 2;
                    pictures += u128::from(bounds.frames) * frame;
                    for (stream, count) in audio_streams.iter().zip(&bounds.samples) {
                        samples += u128::from(*count) * u128::from(stream.channels) * 4;
                    }
                    files += 1 + audio_streams.len() as u128;
                }
                Format::Audio(format) => {
                    let count = bounds.samples.first().copied().unwrap_or(0);
                    samples += u128::from(count) * u128::from(format.channels) * 4;
                    files += 1;
                }
            }
        }
        let raw = pictures + samples;
        let bytes = |count: u128| u64::try_from(count).unwrap_or(u64::MAX);
        Self {
            memory_bytes: MEMORY_LIMIT,
            wall_time: TIME_BASE + Duration::from_secs(u64::try_from(seconds).unwrap_or(u64::MAX)),
            disk_floor: DISK_FLOOR,
            disk_estimate: bytes(pictures / u128::from(COPY_ESTIMATE_DIVISOR) + samples),
            copies_bytes: bytes(
                raw + raw / COPY_ALLOWANCE_DIVISOR + files * COPY_ALLOWANCE_PER_FILE,
            ),
        }
    }
}

/// The console binary and the libraries beside it, as a private copy the confined
/// process can load, and how to start it.
#[derive(Clone, Debug)]
pub struct Runtime {
    directory: PathBuf,
    executable: PathBuf,
    arguments: Vec<OsString>,
}

/// One editing copy the confined process wrote into the copies directory.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Copy {
    /// File name inside the copies directory.
    pub file: String,
    /// Index of the stream among the medium's video or audio streams.
    pub stream: u32,
    pub video: bool,
    /// Frames of a video copy, sample frames of an audio copy.
    pub units: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CheckedMedium {
    pub id: String,
    pub measured: Measured,
    pub copies: Vec<Copy>,
}

/// A package whose media passed the check, with its editing copies.
#[derive(Debug)]
pub struct Checked {
    /// The directory of the editing copies, inside the staging root.
    pub copies: PathBuf,
    pub media: Vec<CheckedMedium>,
    /// Warnings and notes of the media verdict (MED-013, an assumed colour).
    pub report: Report,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Request {
    package: PathBuf,
    copies: PathBuf,
    media: Vec<Asked>,
    /// Evidence tests only: a question the test build of the child answers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    probe: Option<serde_json::Value>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Asked {
    id: String,
    /// Package path of the medium's file.
    file: String,
    /// The declared frame rate of a video medium; its copy runs at this rate.
    frame_rate: Option<(u32, u32)>,
    /// Name stem of this medium's copies.
    copy: String,
    /// The most frames a video stream may hold ([`media::bounds`]). A stream that
    /// passes it ends the reading of the medium.
    max_frames: u64,
    /// Likewise the most sample frames of each declared sound stream, in order. A
    /// sound stream beyond these is not decoded.
    max_samples: Vec<u64>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Answer {
    media: Vec<Answered>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    probe: Option<serde_json::Value>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Answered {
    id: String,
    measured: Measured,
    copies: Vec<Copy>,
}

fn refusal(code: &str, message: impl Into<String>) -> Report {
    Report::blocked(Issue::error(code, "", message))
}

/// Checks the media of a staged package in the confined process and has it write
/// the editing copies into `copies/` of the staging root. The codes of a failure
/// that is not a media rule: SBX-001 the process could not be confined or started,
/// SBX-002 it exceeded its memory limit, SBX-003 its time limit, SBX-004 it ended
/// without an answer, SBX-005 its answer is not what was asked for, SBX-006 the
/// volume of the copies has not enough free space, SBX-007 the process wrote more
/// than the declared media allow.
pub fn check(
    staged: &Staged,
    manifest: &Manifest,
    runtime: &Runtime,
    limits: Limits,
    cancel: &AtomicBool,
) -> Result<Checked, Report> {
    let copies = staged.root().join(COPIES);
    fs::create_dir(&copies).map_err(|error| {
        refusal(
            "SBX-001",
            format!("Cannot create the copies directory: {error}"),
        )
    })?;
    let request = Request {
        package: staged.package(),
        copies: copies.clone(),
        media: manifest
            .media
            .iter()
            .enumerate()
            .map(|(index, medium)| {
                let bounds = media::bounds(medium);
                Asked {
                    id: medium.id.clone(),
                    file: medium.path.clone(),
                    frame_rate: match &medium.format {
                        Format::Video { frame_rate, .. } => Some((frame_rate.num, frame_rate.den)),
                        Format::Audio(_) => None,
                    },
                    copy: format!("m{index:04}"),
                    max_frames: bounds.frames,
                    max_samples: bounds.samples,
                }
            })
            .collect(),
        probe: None,
    };
    let outcome = ask(&request, runtime, limits, cancel).and_then(|answer| {
        let media = accept(&request, answer)?;
        let measured: BTreeMap<_, _> = media
            .iter()
            .map(|medium| (medium.id.clone(), medium.measured.clone()))
            .collect();
        let report = media::judge(manifest, &measured);
        if report.valid && report.accepted {
            Ok(Checked {
                copies: copies.clone(),
                media,
                report,
            })
        } else {
            Err(report)
        }
    });
    if outcome.is_err() {
        // What the process wrote is this run's own data and is not kept.
        let _ = fs::remove_dir_all(&copies);
    }
    outcome
}

/// Sends one request to a new confined process and reads its answer.
fn ask(
    request: &Request,
    runtime: &Runtime,
    limits: Limits,
    cancel: &AtomicBool,
) -> Result<Answer, Report> {
    let text = serde_json::to_vec(request).expect("a request serializes");
    let bytes = launch(request, &text, runtime, limits, cancel)?;
    // The answer comes from a process that read untrusted media: it is parsed like
    // a manifest, bounded and without duplicate names, before it is believed.
    let parsed = json::parse(&bytes).map_err(|issue| {
        refusal(
            "SBX-005",
            format!("The answer is not strict JSON: {}", issue.message),
        )
    })?;
    serde_json::from_value(parsed.value)
        .map_err(|error| refusal("SBX-005", format!("The answer has another shape: {error}")))
}

#[cfg(windows)]
fn launch(
    request: &Request,
    text: &[u8],
    runtime: &Runtime,
    limits: Limits,
    cancel: &AtomicBool,
) -> Result<Vec<u8>, Report> {
    windows::run(
        runtime,
        &request.package,
        &request.copies,
        text,
        limits,
        cancel,
    )
}

/// Each platform needs its own confinement and its own evidence (spec 13.2). There
/// is none for this one, and no media are read without it.
#[cfg(not(windows))]
fn launch(
    _: &Request,
    _: &[u8],
    _: &Runtime,
    _: Limits,
    _: &AtomicBool,
) -> Result<Vec<u8>, Report> {
    Err(refusal(
        "SBX-001",
        "The confined media check is not available on this platform.",
    ))
}

/// The answer names exactly the media that were asked for, in order, and only
/// copies whose names were given out, each a plain file in the copies directory.
fn accept(request: &Request, answer: Answer) -> Result<Vec<CheckedMedium>, Report> {
    let wrong = |what: &str| refusal("SBX-005", format!("The answer {what}."));
    if answer.media.len() != request.media.len() {
        return Err(wrong("does not cover every medium"));
    }
    let mut checked = Vec::new();
    for (asked, answered) in request.media.iter().zip(answer.media) {
        if answered.id != asked.id {
            return Err(wrong("names another medium"));
        }
        for copy in &answered.copies {
            let expected = child::copy_name(&asked.copy, copy.video, copy.stream);
            let file = request.copies.join(&copy.file);
            let plain = fs::symlink_metadata(&file).is_ok_and(|metadata| metadata.is_file());
            if copy.file != expected || !plain {
                return Err(wrong(
                    "names a copy that was not asked for or is not a file",
                ));
            }
        }
        checked.push(CheckedMedium {
            id: answered.id,
            measured: answered.measured,
            copies: answered.copies,
        });
    }
    Ok(checked)
}

#[cfg(windows)]
pub use runtime::installed;

#[cfg(not(windows))]
/// The confined media check has its own evidence per platform (spec 13.2); there
/// is none for this one yet.
pub fn installed() -> Result<Runtime, Report> {
    Err(refusal(
        "SBX-001",
        "The confined media check is not available on this platform.",
    ))
}
