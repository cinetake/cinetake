//! Private one-request child transport.
//! Called on the transcription worker, never during egui paint.
mod profile;
mod protocol;
mod word_release_identity;
mod words;
pub use profile::ModelProfile;
pub(crate) use words::{NativeResult, RawTextToken};
#[cfg(windows)]
mod windows_job;

use super::release_identity;
use ct_engine::transcription::{PreparedAudio, RawSegment};
use sha2::{Digest, Sha256};
use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub(super) const MAX_FRAMES: usize = 960_000;
pub(super) const MAX_SEGMENTS: usize = 4096;
pub(super) const MAX_TEXT: usize = 1_048_576;
pub(super) const MAX_ONE_TEXT: usize = 65_536;
const STDERR_CAP: usize = 65_536;
pub(super) const MODEL_BYTES: u64 = 264_464_607;
pub(super) const VAD_BYTES: u64 = 885_098;
pub(super) const MODEL_SHA: &str =
    "49c8fb02b65e6049d5fa6c04f81f53b867b5ec9540406812c643f177317f779f";
pub(super) const VAD_SHA: &str = "2aa269b785eeb53a82983a20501ddf7c1d9c48e33ab63a41391ac6c9f7fb6987";
const STARTUP_LIMIT: Duration = Duration::from_secs(60);
const JOB_LIMIT: Duration = Duration::from_secs(600);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    German,
    English,
}
impl Language {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::German => "de",
            Self::English => "en",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RuntimeConfig {
    profile: ModelProfile,
    model: PathBuf,
    vad: PathBuf,
}
impl RuntimeConfig {
    /// Chooses existing model files only. Hashing and all copies occur on the
    /// cancellable worker, not here; this does not mean the runtime is ready.
    pub(crate) fn installed(model: PathBuf, vad: PathBuf) -> Result<Self, Error> {
        Self::installed_profile(ModelProfile::SmallQ8, model, vad)
    }
    pub(crate) fn installed_profile(
        profile: ModelProfile,
        model: PathBuf,
        vad: PathBuf,
    ) -> Result<Self, Error> {
        for path in [&model, &vad] {
            if !path.is_absolute() || !path.is_file() {
                return Err(Error::new(
                    ErrorKind::Unavailable,
                    "absolute existing model file required",
                ));
            }
        }
        Ok(Self {
            profile,
            model: model.canonicalize()?,
            vad: vad.canonicalize()?,
        })
    }
    pub(crate) fn profile(&self) -> ModelProfile {
        self.profile
    }
    pub(crate) fn model_path(&self) -> &Path {
        &self.model
    }
    pub(crate) fn vad_path(&self) -> &Path {
        &self.vad
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ErrorKind {
    Cancelled,
    TimedOut,
    Unavailable,
    ModelMismatch,
    Protocol,
    Native,
    Io,
    Cleanup,
}
#[derive(Debug)]
pub(crate) struct Error {
    pub(crate) kind: ErrorKind,
    pub(crate) detail: String,
}
impl Error {
    fn new(kind: ErrorKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }
    fn protocol(detail: impl Into<String>) -> Self {
        Self::new(ErrorKind::Protocol, detail)
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.detail)
    }
}
impl std::error::Error for Error {}
impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::new(ErrorKind::Io, error.to_string())
    }
}
fn cancelled(cancel: &AtomicBool) -> Result<(), Error> {
    if cancel.load(Ordering::Acquire) {
        Err(Error::new(ErrorKind::Cancelled, "cancelled"))
    } else {
        Ok(())
    }
}

/// Hashes describe bytes copied from the open file, not a later reopening of
/// the user's mutable path. Files handed to the helper are private snapshots.
fn snapshot(
    source: &Path,
    destination: &Path,
    bytes: u64,
    expected: [u8; 32],
    cancel: &AtomicBool,
) -> Result<File, Error> {
    cancelled(cancel)?;
    let mut input = File::open(source)?;
    if !input.metadata()?.is_file() || input.metadata()?.len() != bytes {
        return Err(Error::new(
            ErrorKind::ModelMismatch,
            "runtime file size mismatch",
        ));
    }
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destination)?;
    let mut hash = Sha256::new();
    let mut total = 0_u64;
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        cancelled(cancel)?;
        let read = input.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        total = total
            .checked_add(read as u64)
            .ok_or_else(|| Error::protocol("runtime byte count overflow"))?;
        if total > bytes {
            return Err(Error::new(ErrorKind::ModelMismatch, "runtime file grew"));
        }
        hash.update(&buffer[..read]);
        output.write_all(&buffer[..read])?;
    }
    if total != bytes || <[u8; 32]>::from(hash.finalize()) != expected {
        return Err(Error::new(
            ErrorKind::ModelMismatch,
            "runtime SHA-256 mismatch",
        ));
    }
    output.flush()?;
    drop(output);
    cancelled(cancel)?;
    let mut lock = OpenOptions::new();
    lock.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        lock.share_mode(1); // FILE_SHARE_READ: deny write/delete while the child owns these bytes.
    }
    Ok(lock.open(destination)?)
}

struct VerifiedRuntime {
    helper: PathBuf,
    model: PathBuf,
    vad: PathBuf,
    nonce: [u8; 16],
    directory_path: PathBuf,
    _files: Vec<File>,
    _directory: tempfile::TempDir,
}
impl VerifiedRuntime {
    fn close(self) -> Result<(), Error> {
        let Self {
            _files, _directory, ..
        } = self;
        drop(_files);
        _directory
            .close()
            .map_err(|error| Error::new(ErrorKind::Cleanup, error.to_string()))
    }
    fn prepare(config: &RuntimeConfig, cancel: &AtomicBool) -> Result<Self, Error> {
        cancelled(cancel)?;
        let profile = config.profile();
        let helper_hash = profile.helper_sha256().ok_or_else(|| {
            Error::new(
                ErrorKind::Unavailable,
                "speech helper release identity is not installed",
            )
        })?;
        let helper_bytes = profile
            .helper_bytes()
            .filter(|n| *n > 0 && *n <= 64 * 1024 * 1024)
            .ok_or_else(|| {
                Error::new(
                    ErrorKind::Unavailable,
                    "speech helper byte count is not installed",
                )
            })?;
        let exe = std::env::current_exe()?;
        let install = exe.parent().ok_or_else(|| {
            Error::new(ErrorKind::Unavailable, "application directory unavailable")
        })?;
        let filename = profile.helper_filename();
        let source_helper = install.join(filename);
        if !source_helper.is_file() {
            return Err(Error::new(
                ErrorKind::Unavailable,
                "adjacent speech helper is missing",
            ));
        }
        let directory = tempfile::Builder::new().prefix("ct-speech-").tempdir()?;
        let directory_path = directory.path().canonicalize()?;
        let helper = directory_path.join(filename);
        let model = directory_path.join("model.bin");
        let vad = directory_path.join("vad.bin");
        let files = vec![
            snapshot(
                &source_helper,
                &helper,
                helper_bytes,
                protocol::hash32(helper_hash)?,
                cancel,
            )
            .map_err(|e| {
                if e.kind == ErrorKind::Cancelled {
                    e
                } else {
                    Error::new(ErrorKind::Unavailable, e.detail)
                }
            })?,
            snapshot(
                &config.model,
                &model,
                profile.model_bytes(),
                protocol::hash32(profile.model_sha())?,
                cancel,
            )?,
            snapshot(
                &config.vad,
                &vad,
                VAD_BYTES,
                protocol::hash32(VAD_SHA)?,
                cancel,
            )?,
        ];
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o700))?;
        }
        let digest = Sha256::digest(directory_path.as_os_str().as_encoded_bytes());
        let mut nonce = [0; 16];
        nonce.copy_from_slice(&digest[..16]);
        Ok(Self {
            helper,
            model,
            vad,
            nonce,
            directory_path,
            _files: files,
            _directory: directory,
        })
    }
}

enum Event {
    Ready,
    StdoutDone(Result<NativeResult, Error>),
    StderrDone(Result<(), Error>),
    WriteDone(Result<(), Error>),
}

struct OwnedChild {
    child: Child,
    threads: Vec<JoinHandle<()>>,
    reaped: bool,
    #[cfg(windows)]
    job: Option<windows_job::Job>,
}
impl OwnedChild {
    fn close(&mut self) -> Result<(), Error> {
        #[cfg(windows)]
        drop(self.job.take()); // Close sole Job handle before wait/join.
        // Terminate only the exact child handle owned by this run. No PID lookup,
        // process-name kill, shell process or whole-job retry.
        if !self.reaped {
            if !matches!(self.child.try_wait(), Ok(Some(_))) {
                let _ = self.child.kill();
            }
            self.child
                .wait()
                .map_err(|e| Error::new(ErrorKind::Cleanup, e.to_string()))?;
            self.reaped = true;
        }
        let mut panicked = false;
        for handle in self.threads.drain(..) {
            panicked |= handle.join().is_err();
        }
        if panicked {
            return Err(Error::new(ErrorKind::Cleanup, "speech I/O thread panicked"));
        }
        Ok(())
    }
}
impl Drop for OwnedChild {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

fn spawn_io(
    owned: &mut OwnedChild,
    name: &str,
    work: impl FnOnce() + Send + 'static,
) -> Result<(), Error> {
    owned
        .threads
        .push(thread::Builder::new().name(name.into()).spawn(work)?);
    Ok(())
}

/// Only the cropped PCM is sent. Exact source/crop/project authority remains
/// in the controller and mapper. No temporary WAV or transcript is written.
pub(crate) fn run(
    config: &RuntimeConfig,
    audio: &PreparedAudio,
    language: Language,
    cancel: &AtomicBool,
    recognizing: impl FnMut(),
) -> Result<Vec<RawSegment>, Error> {
    if config.profile() == ModelProfile::TurboWordPoints {
        return Err(Error::protocol(
            "word profile requires complete token result",
        ));
    }
    Ok(run_detailed(config, audio, language, cancel, recognizing)?.segments)
}

pub(crate) fn run_detailed(
    config: &RuntimeConfig,
    audio: &PreparedAudio,
    language: Language,
    cancel: &AtomicBool,
    recognizing: impl FnMut(),
) -> Result<NativeResult, Error> {
    if audio.frames != audio.pcm16.len() as u64 {
        return Err(Error::protocol("invalid admitted audio frame count"));
    }
    run_pcm(config, &audio.pcm16, language, cancel, recognizing)
}

/// One request for a contiguous part of admitted audio: a long source sends its
/// windows one by one. Segment samples are relative to `pcm`.
pub(crate) fn run_pcm(
    config: &RuntimeConfig,
    pcm: &[i16],
    language: Language,
    cancel: &AtomicBool,
    mut recognizing: impl FnMut(),
) -> Result<NativeResult, Error> {
    let profile = config.profile();
    if pcm.is_empty() || pcm.len() > profile.max_frames() {
        return Err(Error::protocol("invalid admitted audio frame count"));
    }
    let runtime = VerifiedRuntime::prepare(config, cancel)?;
    cancelled(cancel)?;
    let mut command = Command::new(&runtime.helper);
    command
        .args(["--model"])
        .arg(&runtime.model)
        .arg("--vad")
        .arg(&runtime.vad)
        .arg("--nonce")
        .arg(protocol::hex(&runtime.nonce))
        .arg("--language")
        .arg(language.code())
        .current_dir(&runtime.directory_path)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    // Guard exists before taking pipes or spawning any I/O thread.
    #[cfg(windows)]
    let job = windows_job::Job::new().map_err(|e| {
        Error::new(
            ErrorKind::Unavailable,
            format!("speech isolation unavailable: {e}"),
        )
    })?;
    let mut owned = OwnedChild {
        child: command.spawn()?,
        threads: Vec::new(),
        reaped: false,
        #[cfg(windows)]
        job: Some(job),
    };
    #[cfg(windows)]
    owned
        .job
        .as_ref()
        .ok_or_else(|| Error::protocol("missing owned Job"))?
        .assign(&owned.child)
        .map_err(|e| {
            Error::new(
                ErrorKind::Unavailable,
                format!("speech child isolation refused: {e}"),
            )
        })?;
    let answer = run_owned(
        &mut owned,
        &runtime,
        profile,
        pcm,
        language,
        cancel,
        &mut recognizing,
    );
    // Completion/cancellation is published only after all owned child I/O and
    // process resources are reaped. Model locks outlive this cleanup.
    owned.close()?;
    runtime.close()?;
    cancelled(cancel)?;
    answer
}

fn run_owned(
    owned: &mut OwnedChild,
    runtime: &VerifiedRuntime,
    profile: ModelProfile,
    pcm: &[i16],
    language: Language,
    cancel: &AtomicBool,
    recognizing: &mut impl FnMut(),
) -> Result<NativeResult, Error> {
    let stdout = owned
        .child
        .stdout
        .take()
        .ok_or_else(|| Error::protocol("missing stdout pipe"))?;
    let stderr = owned
        .child
        .stderr
        .take()
        .ok_or_else(|| Error::protocol("missing stderr pipe"))?;
    let mut stdin = owned.child.stdin.take();
    let (tx, rx) = mpsc::channel();
    let output_tx = tx.clone();
    let nonce = runtime.nonce;
    let frames = pcm.len() as u64;
    spawn_io(owned, "speech-output", move || {
        let ready_tx = output_tx.clone();
        let ready = || {
            let _ = ready_tx.send(Event::Ready);
        };
        let result = match profile {
            ModelProfile::SmallQ8 => protocol::read_output(stdout, nonce, language, ready)
                .map(NativeResult::segments_only),
            ModelProfile::LargeV3TurboQ8 => {
                protocol::read_output_for_profile(stdout, nonce, language, profile, ready)
                    .map(NativeResult::segments_only)
            }
            ModelProfile::TurboWordPoints => {
                protocol::read_word_output(stdout, nonce, language, frames, ready)
            }
        };
        let _ = output_tx.send(Event::StdoutDone(result));
    })?;
    let error_tx = tx.clone();
    spawn_io(owned, "speech-diagnostics", move || {
        let result = drain_stderr(stderr);
        let _ = error_tx.send(Event::StderrDone(result));
    })?;
    let start = Instant::now();
    let mut ready = false;
    let mut output = None;
    let mut errors_done = false;
    let mut write_done = false;
    let mut exit: Option<ExitStatus> = None;
    loop {
        cancelled(cancel)?;
        if start.elapsed() >= profile.job_limit() || (!ready && start.elapsed() >= STARTUP_LIMIT) {
            return Err(Error::new(
                ErrorKind::TimedOut,
                "speech worker deadline exceeded",
            ));
        }
        if exit.is_none() {
            exit = owned.child.try_wait()?;
        }
        if exit.as_ref().is_some_and(|s| !s.success()) {
            return Err(Error::new(
                ErrorKind::Native,
                "speech worker exited unsuccessfully",
            ));
        }
        if output.is_some() && errors_done && write_done && exit.is_some() {
            cancelled(cancel)?;
            return output.ok_or_else(|| Error::protocol("missing result"));
        }
        match rx.recv_timeout(Duration::from_millis(20)) {
            Ok(Event::Ready) => {
                if ready {
                    return Err(Error::protocol("duplicate readiness"));
                }
                ready = true;
                cancelled(cancel)?;
                let pipe = stdin
                    .take()
                    .ok_or_else(|| Error::protocol("missing stdin pipe"))?;
                let pcm: Arc<[i16]> = Arc::from(pcm);
                let write_tx = tx.clone();
                spawn_io(owned, "speech-input", move || {
                    let result = match profile {
                        ModelProfile::SmallQ8 => protocol::write_input(pipe, nonce, &pcm),
                        ModelProfile::LargeV3TurboQ8 | ModelProfile::TurboWordPoints => {
                            protocol::write_input_for_profile(pipe, nonce, &pcm, profile)
                        }
                    };
                    let _ = write_tx.send(Event::WriteDone(result));
                })?;
            }
            Ok(Event::StdoutDone(result)) => {
                if !ready {
                    return result.and_then(|_| Err(Error::protocol("result before readiness")));
                }
                output = Some(result?);
            }
            Ok(Event::StderrDone(result)) => {
                result?;
                errors_done = true;
            }
            Ok(Event::WriteDone(result)) => {
                result?;
                write_done = true;
                recognizing();
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(Error::protocol("speech I/O disconnected"));
            }
        }
    }
}

fn drain_stderr(mut input: impl Read) -> Result<(), Error> {
    let mut used = 0;
    let mut buffer = [0; 4096];
    loop {
        let read = input.read(&mut buffer)?;
        if read == 0 {
            return Ok(());
        }
        used += read;
        if used > STDERR_CAP {
            return Err(Error::protocol("speech diagnostic byte limit exceeded"));
        }
    }
}

#[cfg(test)]
mod tests;
