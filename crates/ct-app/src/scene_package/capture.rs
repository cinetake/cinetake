//! One immutable B1 render plan. This module does not render, publish or infer provenance.
//! Resource hashes describe the declared original-file inventory; codec secondary
//! I/O must be separately refused by the caller's native admission policy.
use std::{
    io,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use ct_engine::{
    captions::CaptionExport,
    export::{ExportJob, ExportKind, PassMode},
};
use ct_i18n::{Language, Translator};
use ct_media::{AudioSettings, Chapter, Container};
use ct_model::{ClipSource, FrameRate, Project, Time, Timeline, time::TICKS_PER_SECOND};
use sha2::{Digest, Sha256};

mod identity;
mod resources;
#[cfg(test)]
mod tests;

pub const MAX_RESOURCES: usize = 4096;
const MAX_PROJECT_BYTES: usize = 64 * 1024 * 1024;
const MAX_IDENTITY_BYTES: usize = 64 * 1024;
const MAX_TICKS: i64 = (1_i64 << 53) - 1;
const MAX_DURATION: i64 = TICKS_PER_SECOND * 24 * 60 * 60;

/// Identity of the actual loaded font database, fallback mappings and shaping
/// environment. Family names alone are insufficient. `identity` must also cover
/// in-memory font bytes; all file-backed font sources belong in `files`.
/// The caller supplies and rechecks this against the renderer actually used.
#[derive(Debug, Clone)]
pub struct FontEnvironment {
    pub identity: String,
    pub files: Vec<PathBuf>,
}

/// Must describe the actual renderer/build/codec/GPU environment, not only an app
/// version. This explicit dependency is mandatory even for currently text-free plans.
#[derive(Debug, Clone)]
pub struct RenderEnvironment {
    pub renderer: String,
    pub renderer_files: Vec<PathBuf>,
    pub fonts: FontEnvironment,
}

/// Planned counts on the encoded output's zero-based clock. These are NOT probe
/// results. Only the caller's actual frame/sample/priming validation can establish
/// media duration and codec support for the outgoing manifest.
#[derive(Debug, Clone, PartialEq)]
pub struct ExpectedOutput {
    pub frames: u64,
    pub video_end: Time,
    pub audio_samples: u64,
    pub audio_end: Time,
    pub presentation_end: Time,
    pub size: [u32; 2],
    pub frame_rate: FrameRate,
    pub audio: AudioSettings,
}

#[derive(Clone)]
pub struct Capture {
    project: Arc<Project>,
    job: ExportJob,
    chapters: Vec<Chapter>,
    expected: ExpectedOutput,
    identity: Arc<Vec<u8>>,
    resources: Arc<Vec<resources::Pinned>>,
}

impl Capture {
    /// Captures model/options/language and opens local read pins; hashes are deferred
    /// to fingerprint(). Native opens/metadata calls retain their OS blocking limits.
    /// The caller owns document/revision/selection lifecycle admission separately.
    pub fn new(
        project: &Project,
        job: &ExportJob,
        language: Language,
        environment: RenderEnvironment,
    ) -> io::Result<Self> {
        let expected = expected_output(job)?;
        project.validate_media_references().map_err(invalid)?;
        project.timeline.validate().map_err(invalid)?;
        if project.media.iter().any(|m| m.path.as_os_str().is_empty()) {
            return Err(invalid("empty original media path"));
        }
        for label in [&environment.renderer, &environment.fonts.identity] {
            if label.is_empty() || label.len() > MAX_IDENTITY_BYTES || label.contains('\0') {
                return Err(invalid(
                    "renderer and complete font identities are required",
                ));
            }
        }
        let json = project.to_json(None).map_err(|e| invalid(e.to_string()))?;
        if json.len() > MAX_PROJECT_BYTES {
            return Err(invalid("captured project byte limit"));
        }
        admit_markers(&project.timeline, &mut 0, &mut 0)?;
        let translator = Translator::new(language);
        // The B1 manifest always retains project chapters, independently of the
        // optional MP4 chapter mux flag. No synthetic start-zero chapter is added.
        let chapters = ct_engine::export::collect_chapters(project, job.range, |number| {
            let args = [("number", ct_i18n::Value::from(number as i64))]
                .into_iter()
                .collect();
            translator.format("html-player-chapter", Some(&args))
        });
        let identity = identity::encode(&json, job, language, &environment, &chapters)?;
        let resources = resources::collect(
            project,
            &environment.fonts.files,
            &environment.renderer_files,
        )?;
        Ok(Self {
            project: Arc::new(project.clone()),
            job: job.clone(),
            chapters,
            expected,
            identity: Arc::new(identity),
            resources: Arc::new(resources),
        })
    }

    pub fn project(&self) -> &Project {
        &self.project
    }
    /// Destination is excluded from render identity. The caller supplies a new
    /// owned staging path and uses the captured chapters through its exporter hook.
    pub fn render_job_at(&self, path: PathBuf) -> ExportJob {
        ExportJob {
            path,
            ..self.job.clone()
        }
    }
    pub fn chapters(&self) -> &[Chapter] {
        &self.chapters
    }
    pub fn expected_output(&self) -> &ExpectedOutput {
        &self.expected
    }

    /// Hash on a worker. Keep the returned owner alive through render/reuse and
    /// publication; verify again at those boundaries. No proxy paths are inventoried.
    pub fn fingerprint(&self, cancel: &AtomicBool) -> io::Result<ResourceCapture> {
        check_cancel(cancel)?;
        let mut hash = Sha256::new();
        field(&mut hash, b"ct-scene-render-capture-v1");
        field(&mut hash, &self.identity);
        let mut records = Vec::with_capacity(self.resources.len());
        for pin in self.resources.iter() {
            let record = pin.record(cancel)?;
            field(&mut hash, record.path.as_bytes());
            field(&mut hash, &record.bytes.to_le_bytes());
            field(&mut hash, record.sha256.as_bytes());
            records.push(record);
        }
        check_cancel(cancel)?;
        Ok(ResourceCapture {
            fingerprint: format!("{:x}", hash.finalize()),
            records,
            pins: self.resources.clone(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceRecord {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
}

/// Retains source pins; this is not an authorization or a persistent render store.
pub struct ResourceCapture {
    fingerprint: String,
    records: Vec<ResourceRecord>,
    pins: Arc<Vec<resources::Pinned>>,
}

/// Identity of the actual authored project and all declared original resources,
/// without the current executable/GPU/system-font environment. This only locates
/// a previously evaluated take version. New media still require Capture's full
/// render identity and native output audit. No proxy or destination is included.
pub(super) fn authored_capture(
    project: &Project,
    cancel: &AtomicBool,
) -> io::Result<ResourceCapture> {
    check_cancel(cancel)?;
    project.validate_media_references().map_err(invalid)?;
    project.timeline.validate().map_err(invalid)?;
    let json = project.to_json(None).map_err(|e| invalid(e.to_string()))?;
    if json.len() > MAX_PROJECT_BYTES {
        return Err(invalid("captured project byte limit"));
    }
    let identity = identity::authored_json(&json)?;
    let pins = Arc::new(resources::collect(project, &[], &[])?);
    let mut hash = Sha256::new();
    field(&mut hash, b"ct-take-authored-state-v1");
    field(&mut hash, &identity);
    let mut records = Vec::with_capacity(pins.len());
    for pin in pins.iter() {
        let record = pin.record(cancel)?;
        field(&mut hash, record.path.as_bytes());
        field(&mut hash, &record.bytes.to_le_bytes());
        field(&mut hash, record.sha256.as_bytes());
        records.push(record);
    }
    check_cancel(cancel)?;
    Ok(ResourceCapture {
        fingerprint: format!("{:x}", hash.finalize()),
        records,
        pins,
    })
}
impl ResourceCapture {
    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }
    #[cfg(test)]
    pub fn resources(&self) -> &[ResourceRecord] {
        &self.records
    }
    pub fn verify(&self, cancel: &AtomicBool) -> io::Result<()> {
        check_cancel(cancel)?;
        for (pin, original) in self.pins.iter().zip(&self.records) {
            if pin.record(cancel)? != *original {
                return Err(changed());
            }
        }
        check_cancel(cancel)
    }
}

fn expected_output(job: &ExportJob) -> io::Result<ExpectedOutput> {
    let ExportKind::Video {
        encoder,
        rate,
        audio: Some(audio),
        passes,
        software_fallback,
        keyframe_interval,
        ..
    } = &job.kind
    else {
        return Err(invalid("B1 requires software H264 video with AAC audio"));
    };
    if encoder != "libx264"
        || audio.encoder != "aac"
        || *passes != PassMode::Single
        || software_fallback.is_some()
        || job.mux.container != Container::Mp4
        || !matches!(
            job.captions,
            CaptionExport::Off | CaptionExport::BurnIn | CaptionExport::Soft
        )
        || !matches!(audio.sample_rate, 44_100 | 48_000)
        || !matches!(audio.channels, 1 | 2)
        || keyframe_interval == &Some(0)
        || audio
            .bitrate
            .is_some_and(|v| !(8_000..=512_000).contains(&v))
    {
        return Err(invalid("unsupported B1 render profile"));
    }
    rate.validate().map_err(|e| invalid(e.to_string()))?;
    if matches!(rate, ct_media::RateControl::Quality(q) if *q > 51) {
        return Err(invalid("invalid H264 quality"));
    }
    if job
        .size
        .iter()
        .any(|v| !(2..=8192).contains(v) || v % 2 != 0)
        || u64::from(job.size[0]) * u64::from(job.size[1]) > 40_000_000
    {
        return Err(invalid("B1 requires even output dimensions"));
    }
    let (start, end) = (job.range.0.ticks(), job.range.1.ticks());
    if start < 0 || end <= start || end > MAX_TICKS {
        return Err(invalid("invalid captured range"));
    }
    let duration = i128::from(end) - i128::from(start);
    if duration > i128::from(MAX_DURATION) {
        return Err(invalid("B1 duration exceeds 24 hours"));
    }
    let FrameRate { num, den } = job.frame_rate;
    if num == 0
        || den == 0
        || num > 1_000_000
        || den > 1_000_000
        || gcd(num, den) != 1
        || num < den
        || u64::from(num) > 120 * u64::from(den)
    {
        return Err(invalid("invalid B1 media frame rate"));
    }
    let numerator = i128::from(TICKS_PER_SECOND) * i128::from(den);
    if numerator % i128::from(num) != 0 {
        return Err(invalid("B1 render needs an integral frame tick grid"));
    }
    let frame_ticks = numerator / i128::from(num);
    let frames = (duration + frame_ticks - 1) / frame_ticks;
    let video_end = frames * frame_ticks;
    let samples = duration * i128::from(audio.sample_rate) / i128::from(TICKS_PER_SECOND);
    let audio_end = samples * i128::from(TICKS_PER_SECOND / i64::from(audio.sample_rate));
    let presentation_end = video_end.max(audio_end);
    if samples == 0
        || presentation_end > i128::from(MAX_DURATION)
        || i128::from(start) + video_end > i128::from(i64::MAX)
    {
        return Err(invalid("captured output clock is unsupported"));
    }
    Ok(ExpectedOutput {
        frames: frames as u64,
        video_end: Time(video_end as i64),
        audio_samples: samples as u64,
        audio_end: Time(audio_end as i64),
        presentation_end: Time(presentation_end as i64),
        size: job.size,
        frame_rate: job.frame_rate,
        audio: audio.clone(),
    })
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}
fn admit_markers(timeline: &Timeline, count: &mut usize, bytes: &mut usize) -> io::Result<()> {
    for label in timeline.markers.iter().map(|m| m.label.as_str()).chain(
        timeline
            .tracks
            .iter()
            .flat_map(|t| &t.clips)
            .flat_map(|c| &c.markers)
            .map(|m| m.label.as_str()),
    ) {
        *count = count
            .checked_add(1)
            .ok_or_else(|| invalid("chapter count overflow"))?;
        *bytes = bytes
            .checked_add(label.len())
            .ok_or_else(|| invalid("chapter byte overflow"))?;
        if *count > crate::html_export::MAX_MARKERS || *bytes > crate::html_export::MAX_MARKER_BYTES
        {
            return Err(invalid("captured chapter metadata limit"));
        }
    }
    for clip in timeline.tracks.iter().flat_map(|t| &t.clips) {
        if let ClipSource::Group(group) = &clip.source {
            admit_markers(&group.timeline, count, bytes)?;
        }
    }
    Ok(())
}
fn field(hash: &mut Sha256, bytes: &[u8]) {
    hash.update((bytes.len() as u64).to_le_bytes());
    hash.update(bytes);
}
fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}
fn changed() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "captured resource changed")
}
fn check_cancel(cancel: &AtomicBool) -> io::Result<()> {
    if cancel.load(Ordering::Relaxed) {
        Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "capture cancelled",
        ))
    } else {
        Ok(())
    }
}
