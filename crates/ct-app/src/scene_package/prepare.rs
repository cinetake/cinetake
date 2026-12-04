//! Worker-only B1 preparation. A retained snapshot supplies rendering and review;
//! actual decoded presentation clocks, never planned values, enter the receipt.
use super::{
    capture::{Capture, ExpectedOutput, ResourceCapture},
    manifest,
    store::{Artifact, Store},
};
use ct_engine::export::{ExportJob, export_with_chapters};
use ct_media::recording_presentation::{RecordingPresentation, audit_recording};
use ct_model::{MediaInfo, Project, Time};
use ct_render::GpuContext;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

mod environment;

pub(super) struct PrepareRequest {
    pub project: Project,
    pub job: ExportJob,
    pub language: ct_i18n::Language,
    pub store_path: PathBuf,
    pub initialize_store: bool,
    pub gpu: Arc<GpuContext>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PrepareProgress {
    Inspecting,
    Rendering { done: u64, total: u64 },
    Auditing,
    Storing,
}

pub(super) struct Prepared {
    pub(super) capture: Capture,
    pub(super) resources: ResourceCapture,
    pub(super) artifact: Artifact,
    pub(super) presentation: RecordingPresentation,
    /// Where imported synthetic media lie in the recording, from the captured
    /// project on the recording's own clock (B1 provenance).
    pub(super) imported: Vec<ct_model::provenance::Segment>,
    pub(super) info: MediaInfo,
    pub(super) reused: bool,
    store: Store,
    key: [u8; 32],
    environment: environment::Environment,
}

impl Prepared {
    pub(super) fn verify(&self, cancel: &AtomicBool) -> io::Result<()> {
        self.resources.verify(cancel)?;
        self.environment.verify(cancel)?;
        let current = self
            .store
            .lookup(&self.key, cancel)?
            .ok_or_else(|| invalid("prepared render disappeared"))?;
        if current.bytes() != self.artifact.bytes()
            || current.sha256() != self.artifact.sha256()
            || current.metadata() != self.artifact.metadata()
        {
            return Err(invalid("prepared render changed"));
        }
        check(cancel)
    }

    pub(super) fn artifact_mut(&mut self) -> &mut Artifact {
        &mut self.artifact
    }

    pub(super) fn render_key(&self) -> [u8; 32] {
        self.key
    }

    /// Keep this source/environment guard while the package owns its separate
    /// retained read handle. Store lookup rechecks the immutable render receipt.
    pub(super) fn copy_artifact(&self, cancel: &AtomicBool) -> io::Result<Artifact> {
        self.store
            .lookup(&self.key, cancel)?
            .ok_or_else(|| invalid("prepared render disappeared"))
    }

    pub(super) fn chapters(&self) -> &[ct_media::Chapter] {
        self.capture.chapters()
    }

    pub(super) fn range_duration(&self) -> Time {
        let job = self.capture.render_job_at(PathBuf::new());
        job.range.1 - job.range.0
    }
}

/// The segments of imported synthetic media that the captured render evaluates,
/// on the clock of the expected output, which the audit holds the actual file to.
fn imported_segments(capture: &Capture) -> Vec<ct_model::provenance::Segment> {
    let expected = capture.expected_output();
    ct_engine::export::marking::segments(
        capture.project(),
        capture.render_job_at(PathBuf::new()).range,
        ct_engine::export::marking::RecordingClock {
            frame_rate: expected.frame_rate,
            frames: expected.frames,
            sample_rate: expected.audio.sample_rate,
            audio_end: expected.audio_end,
        },
    )
}

pub(super) fn prepare(
    request: PrepareRequest,
    cancel: &AtomicBool,
    progress: impl Fn(PrepareProgress) + Sync,
) -> io::Result<Prepared> {
    check(cancel)?;
    progress(PrepareProgress::Inspecting);
    let environment = environment::Environment::capture(Arc::clone(&request.gpu), cancel)?;
    let capture = Capture::new(
        &request.project,
        &request.job,
        request.language,
        environment.render.clone(),
    )?;
    let resources = capture.fingerprint(cancel)?;
    let imported = imported_segments(&capture);
    let key = fingerprint(resources.fingerprint())?;
    environment.verify(cancel)?;
    let store = if request.initialize_store {
        Store::initialize(&request.store_path)?
    } else {
        Store::open(&request.store_path)?
    };
    let existing = store.lookup(&key, cancel)?;
    let reused = existing.is_some();
    let (artifact, presentation, info) = if let Some(artifact) = existing {
        progress(PrepareProgress::Auditing);
        let (presentation, metadata, info) =
            audit(artifact.path(), capture.expected_output(), cancel)?;
        if artifact.metadata() != &metadata {
            return Err(invalid(
                "stored metadata differs from the actual rendered file",
            ));
        }
        (artifact, presentation, info)
    } else {
        let mut staging = Staging::new(&request.store_path)?;
        let job = capture.render_job_at(staging.output.clone());
        let chapters = if job.chapters {
            capture.chapters()
        } else {
            &[]
        };
        progress(PrepareProgress::Rendering {
            done: 0,
            total: capture.expected_output().frames,
        });
        ct_media::restricted_input::with_primary_files_only(|| {
            export_with_chapters(
                capture.project(),
                &job,
                Some(&request.gpu),
                cancel,
                chapters,
                |value| {
                    progress(PrepareProgress::Rendering {
                        done: value.done,
                        total: value.total,
                    })
                },
            )
        })
        .map_err(|error| native_error(error, cancel))?;
        staging.retain_output()?;
        // A separate read pin denies replacement throughout native audit/probe
        // and store copying. It drops before Staging, whose original identity
        // handle still permits exact owned cleanup without a file-ID reuse gap.
        let _read_pin = staging.pin_for_audit()?;
        check(cancel)?;
        progress(PrepareProgress::Auditing);
        let (presentation, metadata, info) =
            audit(&staging.output, capture.expected_output(), cancel)?;
        resources.verify(cancel)?;
        environment.verify(cancel)?;
        progress(PrepareProgress::Storing);
        let artifact = store.publish(&key, &staging.output, metadata, cancel)?;
        (artifact, presentation, info)
    };
    // Neither a successful native encoder nor a cache hit authorizes a stale
    // review. Original files and actual font/binary environment remain checked.
    resources.verify(cancel)?;
    environment.verify(cancel)?;
    check(cancel)?;
    Ok(Prepared {
        capture,
        resources,
        artifact,
        presentation,
        imported,
        info,
        reused,
        store,
        key,
        environment,
    })
}

fn audit(
    path: &Path,
    expected: &ExpectedOutput,
    cancel: &AtomicBool,
) -> io::Result<(
    RecordingPresentation,
    manifest::RecordingMetadata,
    MediaInfo,
)> {
    let presentation =
        ct_media::restricted_input::with_primary_files_only(|| audit_recording(path, cancel))
            .map_err(|error| native_error(error, cancel))?;
    require_expected(&presentation, expected)?;
    let metadata = audited_metadata(&presentation)?;
    check(cancel)?;
    let mut info = ct_media::restricted_input::with_primary_files_only(|| ct_media::probe(path))
        .map_err(|error| native_error(error, cancel))?;
    // The ordinary probe uses FFmpeg's microsecond container duration. The review
    // can retain the more precise clock established by the actual audit above.
    info.duration = presentation.end;
    check(cancel)?;
    Ok((presentation, metadata, info))
}

fn audited_metadata(
    presentation: &RecordingPresentation,
) -> io::Result<manifest::RecordingMetadata> {
    let metadata = manifest::RecordingMetadata {
        width: presentation.video.size[0],
        height: presentation.video.size[1],
        duration: u64::try_from(presentation.end.ticks())
            .map_err(|_| invalid("negative actual presentation duration"))?,
        frame_rate: manifest::FrameRate {
            num: presentation.video.frame_rate.num,
            den: presentation.video.frame_rate.den,
        },
        audio_streams: vec![manifest::AudioStream {
            sample_rate: presentation.audio.sample_rate,
            channels: u8::try_from(presentation.audio.channels)
                .map_err(|_| invalid("actual channel count is unsupported"))?,
            // The interface language is not a declaration of the spoken language.
            language: None,
        }],
    };
    manifest::validate_output_metadata(&metadata)?;
    Ok(metadata)
}

/// Reuse means retaining the exact old evaluated bytes, not asserting that a
/// new renderer would recreate them. Still audit the stored native presentation.
pub(super) fn audit_stored(
    artifact: &Artifact,
    cancel: &AtomicBool,
) -> io::Result<(RecordingPresentation, MediaInfo)> {
    let presentation = ct_media::restricted_input::with_primary_files_only(|| {
        audit_recording(artifact.path(), cancel)
    })
    .map_err(|error| native_error(error, cancel))?;
    if audited_metadata(&presentation)? != *artifact.metadata() {
        return Err(invalid("stored take differs from its audited metadata"));
    }
    let mut info =
        ct_media::restricted_input::with_primary_files_only(|| ct_media::probe(artifact.path()))
            .map_err(|error| native_error(error, cancel))?;
    info.duration = presentation.end;
    check(cancel)?;
    Ok((presentation, info))
}

fn require_expected(actual: &RecordingPresentation, expected: &ExpectedOutput) -> io::Result<()> {
    if actual.video.frames != expected.frames
        || actual.video.size != expected.size
        || actual.video.frame_rate != expected.frame_rate
        || actual.video.first != Time::ZERO
        || actual.video.end != expected.video_end
        || actual.audio.first != Time::ZERO
        || actual.audio.presented_samples != expected.audio_samples
        || actual.audio.sample_rate != expected.audio.sample_rate
        || actual.audio.channels != expected.audio.channels
        || actual.audio.end != expected.audio_end
        || actual.end != expected.presentation_end
    {
        return Err(invalid(
            "actual encoded presentation differs from the captured render plan",
        ));
    }
    Ok(())
}

fn fingerprint(text: &str) -> io::Result<[u8; 32]> {
    if text.len() != 64
        || !text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(invalid("invalid captured render fingerprint"));
    }
    let mut bytes = [0; 32];
    for (slot, pair) in bytes.iter_mut().zip(text.as_bytes().as_chunks::<2>().0) {
        let digit = |byte: u8| {
            if byte.is_ascii_digit() {
                byte - b'0'
            } else {
                byte - b'a' + 10
            }
        };
        *slot = (digit(pair[0]) << 4) | digit(pair[1]);
    }
    Ok(bytes)
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
fn check(cancel: &AtomicBool) -> io::Result<()> {
    if cancel.load(Ordering::Acquire) {
        Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "recording preparation cancelled",
        ))
    } else {
        Ok(())
    }
}
fn native_error(error: impl std::fmt::Display, cancel: &AtomicBool) -> io::Error {
    if cancel.load(Ordering::Acquire) {
        io::Error::from(io::ErrorKind::Interrupted)
    } else {
        io::Error::other(error.to_string())
    }
}

/// The exporter owns its ordinary private pass workspace. This outer workspace
/// never recursively deletes anything; a foreign added/replaced file survives.
struct Staging {
    root: PathBuf,
    output: PathBuf,
    directory: File,
    owned_output: Option<same_file::Handle>,
}
impl Staging {
    fn new(parent: &Path) -> io::Result<Self> {
        let parent = parent.canonicalize()?;
        let root = tempfile::Builder::new()
            .prefix(".ct-scene-prepare-")
            .tempdir_in(&parent)?
            .keep();
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            use windows_sys::Win32::Storage::FileSystem::*;
            options
                .access_mode(FILE_READ_ATTRIBUTES | DELETE)
                .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT);
        }
        let directory = options.open(&root)?;
        if !directory.metadata()?.is_dir() || fs::symlink_metadata(&root)?.file_type().is_symlink()
        {
            return Err(invalid("render staging is not an ordinary directory"));
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
            if directory.metadata()?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return Err(invalid("render staging directory is a reparse point"));
            }
        }
        Ok(Self {
            output: root.join("recording.mp4"),
            root,
            directory,
            owned_output: None,
        })
    }

    fn retain_output(&mut self) -> io::Result<()> {
        if same_file::Handle::from_file(self.directory.try_clone()?)?
            != same_file::Handle::from_path(&self.root)?
        {
            return Err(invalid("render staging directory changed"));
        }
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            use windows_sys::Win32::Storage::FileSystem::*;
            options
                .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
        }
        let file = options.open(&self.output)?;
        if !file.metadata()?.is_file()
            || fs::symlink_metadata(&self.output)?.file_type().is_symlink()
        {
            return Err(invalid("rendered staging output is not an ordinary file"));
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            use windows_sys::Win32::Storage::FileSystem::*;
            if file.metadata()?.file_attributes()
                & (FILE_ATTRIBUTE_REPARSE_POINT
                    | FILE_ATTRIBUTE_DEVICE
                    | FILE_ATTRIBUTE_OFFLINE
                    | FILE_ATTRIBUTE_RECALL_ON_OPEN
                    | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS)
                != 0
            {
                return Err(invalid(
                    "rendered staging output is not an ordinary local file",
                ));
            }
        }
        self.owned_output = Some(same_file::Handle::from_file(file)?);
        Ok(())
    }

    fn pin_for_audit(&self) -> io::Result<File> {
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            use windows_sys::Win32::Storage::FileSystem::*;
            options
                .share_mode(FILE_SHARE_READ)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
        }
        let file = options.open(&self.output)?;
        let owned = self
            .owned_output
            .as_ref()
            .ok_or_else(|| invalid("rendered staging identity is missing"))?;
        if !same_output(&file, owned.as_file())? {
            return Err(invalid("rendered staging identity changed"));
        }
        Ok(file)
    }
}

#[cfg(windows)]
fn same_output(left: &File, right: &File) -> io::Result<bool> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::*;
    let read = |file: &File| {
        let mut identity = FILE_ID_INFO::default();
        // SAFETY: live retained handles and an initialized fixed-size SDK buffer.
        if unsafe {
            GetFileInformationByHandleEx(
                file.as_raw_handle(),
                FileIdInfo,
                (&mut identity as *mut FILE_ID_INFO).cast(),
                size_of::<FILE_ID_INFO>() as u32,
            )
        } == 0
        {
            Err(io::Error::last_os_error())
        } else {
            Ok((identity.VolumeSerialNumber, identity.FileId.Identifier))
        }
    };
    Ok(read(left)? == read(right)?)
}

#[cfg(not(windows))]
fn same_output(left: &File, right: &File) -> io::Result<bool> {
    Ok(same_file::Handle::from_file(left.try_clone()?)?
        == same_file::Handle::from_file(right.try_clone()?)?)
}

#[cfg(windows)]
impl Drop for Staging {
    fn drop(&mut self) {
        use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
        use windows_sys::Win32::Storage::FileSystem::*;
        let remove = |file: &File| {
            let disposition = FILE_DISPOSITION_INFO { DeleteFile: true };
            // SAFETY: both cleanup handles identify owned objects and carry DELETE.
            // A nonempty directory is refused by the OS; cleanup never recurses.
            unsafe {
                SetFileInformationByHandle(
                    file.as_raw_handle(),
                    FileDispositionInfo,
                    (&disposition as *const FILE_DISPOSITION_INFO).cast(),
                    size_of::<FILE_DISPOSITION_INFO>() as u32,
                );
            }
        };
        if let Some(owned) = &self.owned_output
            && let Ok(file) = OpenOptions::new()
                .read(true)
                .access_mode(FILE_GENERIC_READ | DELETE)
                .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
                .open(&self.output)
            && same_output(&file, owned.as_file()).unwrap_or(false)
        {
            remove(&file);
        }
        drop(self.owned_output.take());
        remove(&self.directory);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ct_media::recording_presentation::{PresentedAudio, PresentedVideo};

    fn clock() -> (ExpectedOutput, RecordingPresentation) {
        let expected = ExpectedOutput {
            frames: 233,
            video_end: Time(5_480_160_000),
            audio_samples: 372_480,
            audio_end: Time(5_475_456_000),
            presentation_end: Time(5_480_160_000),
            size: [32, 16],
            frame_rate: ct_model::FrameRate::FPS_30,
            audio: ct_media::AudioSettings {
                encoder: "aac".into(),
                sample_rate: 48_000,
                channels: 2,
                bitrate: Some(192_000),
            },
        };
        let actual = RecordingPresentation {
            synthetic_reasons: Vec::new(),
            origin: Time::ZERO,
            video: PresentedVideo {
                stream_index: 0,
                size: [32, 16],
                frame_rate: ct_model::FrameRate::FPS_30,
                frames: 233,
                first: Time::ZERO,
                end: Time(5_480_160_000),
            },
            audio: PresentedAudio {
                stream_index: 1,
                sample_rate: 48_000,
                channels: 2,
                decoded_samples: 373_760,
                presented_samples: 372_480,
                leading_skipped_samples: 1024,
                trailing_padding_samples: 256,
                first: Time::ZERO,
                end: Time(5_475_456_000),
            },
            end: Time(5_480_160_000),
        };
        (expected, actual)
    }

    #[test]
    fn actual_partial_frame_clock_is_exact_and_never_clamped_to_the_range() {
        let (expected, actual) = clock();
        assert!(require_expected(&actual, &expected).is_ok());
        assert_ne!(actual.video.end, actual.audio.end);
        for mode in 0..6 {
            let mut changed = actual.clone();
            match mode {
                0 => changed.end = actual.audio.end,
                1 => changed.audio.end.0 += 1,
                2 => changed.audio.presented_samples += 1,
                3 => changed.video.frames -= 1,
                4 => changed.video.first.0 += 1,
                _ => changed.video.size[0] += 2,
            }
            assert!(
                require_expected(&changed, &expected).is_err(),
                "mode {mode}"
            );
        }
    }

    #[test]
    fn fingerprint_parser_requires_the_captured_canonical_sha256() {
        assert_eq!(fingerprint(&"ab".repeat(32)).unwrap(), [0xab; 32]);
        for text in [
            "ab".repeat(31),
            "AB".repeat(32),
            "gz".repeat(32),
            String::new(),
        ] {
            assert!(fingerprint(&text).is_err());
        }
    }

    #[test]
    fn staging_cleanup_removes_only_its_retained_output_and_preserves_other_files() {
        let parent = tempfile::tempdir().unwrap();
        let mut stage = Staging::new(parent.path()).unwrap();
        fs::write(&stage.output, b"generated native output stand-in").unwrap();
        stage.retain_output().unwrap();
        let pin = stage.pin_for_audit().unwrap();
        let root = stage.root.clone();
        fs::write(root.join("foreign.txt"), b"preserve this entry").unwrap();
        drop(pin);
        drop(stage);
        assert!(!root.join("recording.mp4").exists());
        assert_eq!(
            fs::read(root.join("foreign.txt")).unwrap(),
            b"preserve this entry"
        );
        assert_eq!(fs::read_dir(root).unwrap().count(), 1);
    }

    #[test]
    fn replaced_staging_output_is_refused_and_survives_cleanup() {
        let parent = tempfile::tempdir().unwrap();
        let mut stage = Staging::new(parent.path()).unwrap();
        fs::write(&stage.output, b"original owned output").unwrap();
        stage.retain_output().unwrap();
        let moved = parent.path().join("moved-original.mp4");
        fs::rename(&stage.output, &moved).unwrap();
        fs::write(&stage.output, b"a replacement that is not ours").unwrap();
        assert!(stage.pin_for_audit().is_err());
        let output = stage.output.clone();
        drop(stage);
        assert_eq!(fs::read(output).unwrap(), b"a replacement that is not ours");
        assert_eq!(fs::read(moved).unwrap(), b"original owned output");
    }
}

#[cfg(not(windows))]
impl Drop for Staging {
    fn drop(&mut self) {
        if let Some(owned) = &self.owned_output
            && same_file::Handle::from_path(&self.output).is_ok_and(|current| &current == owned)
        {
            let _ = fs::remove_file(&self.output);
        }
        drop(self.owned_output.take());
        if self
            .directory
            .try_clone()
            .and_then(same_file::Handle::from_file)
            .and_then(|held| {
                same_file::Handle::from_path(&self.root).map(|current| held == current)
            })
            .unwrap_or(false)
        {
            let _ = fs::remove_dir(&self.root);
        }
    }
}
