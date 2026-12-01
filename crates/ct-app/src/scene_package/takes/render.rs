//! Per-take B1 evaluation. Authored-state reuse and new-render equivalence are
//! deliberately different authorities; a known missing artifact never rerenders.
use crate::scene_package::{
    capture::{self, ResourceCapture},
    manifest::RecordingMetadata,
    prepare as b1,
    store::{Artifact, Store},
};
use ct_engine::{
    captions::CaptionExport,
    export::{ExportJob, ExportKind, OutputFit, PassMode},
};
use ct_i18n::Language;
use ct_media::{
    AudioSettings, Container, MuxOptions, RateControl,
    recording_presentation::RecordingPresentation,
};
use ct_model::{FrameRate, MediaInfo, Project, Time, time::TICKS_PER_SECOND};
use ct_render::GpuContext;
use std::{
    io,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Format {
    pub size: [u32; 2],
    pub frame_rate: FrameRate,
    pub sample_rate: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Known {
    pub render_key: [u8; 32],
    pub sha256: [u8; 32],
    pub bytes: u64,
    pub metadata: RecordingMetadata,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Progress {
    Capturing,
    Reusing,
    Rendering { done: u64, total: u64 },
    Auditing,
    Storing,
}

pub(crate) struct PreparedTake {
    pub source_key: [u8; 32],
    pub render_key: [u8; 32],
    pub artifact: Artifact,
    pub presentation: RecordingPresentation,
    pub info: MediaInfo,
    /// Known authored state or an exact B1 render-key cache hit; not a version.
    pub reused: bool,
    source: ResourceCapture,
    rendered: Option<b1::Prepared>,
    store: Store,
    expected: Known,
}

impl PreparedTake {
    /// Retain this object until outgoing review/publication retires. A separately
    /// retained on-disk project and active-editor ownership belong to the caller.
    pub(crate) fn verify(&self, cancel: &AtomicBool) -> io::Result<()> {
        self.verified_artifact(cancel).map(drop)
    }

    fn verified_artifact(&self, cancel: &AtomicBool) -> io::Result<Artifact> {
        check(cancel)?;
        if self.source_key != decode_key(self.source.fingerprint())?
            || self.render_key != self.expected.render_key
        {
            return Err(invalid("prepared take identity changed"));
        }
        self.source.verify(cancel)?;
        if let Some(rendered) = &self.rendered {
            rendered.verify(cancel)?;
        }
        if u64::try_from(self.presentation.end.ticks()).ok()
            != Some(self.expected.metadata.duration)
            || self.presentation.video.size
                != [self.expected.metadata.width, self.expected.metadata.height]
        {
            return Err(invalid(
                "take presentation differs from its audited metadata",
            ));
        }
        same_expected(&self.artifact, &self.expected)?;
        lookup_known(&self.store, &self.expected, cancel)
    }

    /// Give the package a separate read handle without transferring this guard.
    /// No duplicate encoder, source-path reopen or model adoption occurs here.
    pub(crate) fn copy_artifact(&self, cancel: &AtomicBool) -> io::Result<Artifact> {
        self.verified_artifact(cancel)
    }
}

/// The chosen store must already be explicitly initialized. The lookup callback
/// reads the caller's stable ledger snapshot; None means no known authored state,
/// not an instruction to repair a damaged known record.
#[allow(
    clippy::too_many_arguments,
    reason = "Explicit worker inputs; no ambient editor, renderer or session state"
)]
pub(crate) fn prepare(
    project: Project,
    known: impl Fn(&[u8; 32]) -> io::Result<Option<Known>>,
    current: Format,
    store_path: PathBuf,
    gpu: Arc<GpuContext>,
    language: Language,
    cancel: &AtomicBool,
    progress: impl Fn(Progress) + Sync,
) -> io::Result<PreparedTake> {
    check(cancel)?;
    progress(Progress::Capturing);
    let source = capture::authored_capture(&project, cancel)?;
    let source_key = decode_key(source.fingerprint())?;
    check(cancel)?;
    if let Some(expected) = known(&source_key)? {
        // Deliberately ignore current output settings and current renderer here.
        // This returns old evaluated bytes, not a claim that today's renderer
        // would reproduce them. Any lookup/audit failure escapes this branch.
        progress(Progress::Reusing);
        let store = Store::open(&store_path)?;
        let artifact = lookup_known(&store, &expected, cancel)?;
        progress(Progress::Auditing);
        let (presentation, info) = b1::audit_stored(&artifact, cancel)?;
        let result = PreparedTake {
            source_key,
            render_key: expected.render_key,
            artifact,
            presentation,
            info,
            reused: true,
            source,
            rendered: None,
            store,
            expected,
        };
        result.verify(cancel)?;
        return Ok(result);
    }

    let job = full_job(&project, current)?;
    check(cancel)?;
    let rendered = b1::prepare(
        b1::PrepareRequest {
            project,
            job,
            language,
            store_path: store_path.clone(),
            initialize_store: false,
            gpu,
        },
        cancel,
        |value| {
            progress(match value {
                b1::PrepareProgress::Inspecting => Progress::Capturing,
                b1::PrepareProgress::Rendering { done, total } => {
                    Progress::Rendering { done, total }
                }
                b1::PrepareProgress::Auditing => Progress::Auditing,
                b1::PrepareProgress::Storing => Progress::Storing,
            })
        },
    )?;
    let artifact = rendered.copy_artifact(cancel)?;
    let expected = Known {
        render_key: rendered.render_key(),
        sha256: artifact.sha256(),
        bytes: artifact.bytes(),
        metadata: artifact.metadata().clone(),
    };
    let result = PreparedTake {
        source_key,
        render_key: expected.render_key,
        artifact,
        presentation: rendered.presentation.clone(),
        info: rendered.info.clone(),
        reused: rendered.reused,
        source,
        rendered: Some(rendered),
        store: Store::open(&store_path)?,
        expected,
    };
    result.verify(cancel)?;
    Ok(result)
}

fn lookup_known(store: &Store, expected: &Known, cancel: &AtomicBool) -> io::Result<Artifact> {
    check(cancel)?;
    let artifact = store
        .lookup(&expected.render_key, cancel)?
        .ok_or_else(|| invalid("known take render is missing; automatic rerender is forbidden"))?;
    same_expected(&artifact, expected)?;
    check(cancel)?;
    Ok(artifact)
}

fn same_expected(artifact: &Artifact, expected: &Known) -> io::Result<()> {
    if artifact.sha256() != expected.sha256
        || artifact.bytes() != expected.bytes
        || artifact.metadata() != &expected.metadata
    {
        return Err(invalid(
            "known take render differs from its immutable content record",
        ));
    }
    Ok(())
}

fn full_job(project: &Project, format: Format) -> io::Result<ExportJob> {
    // Check own ends before Timeline::end(), preserving the model's existing
    // normalization and its negative source-offset semantics.
    project.timeline.validate().map_err(io::Error::other)?;
    let end = project.timeline.end();
    let rate = format.frame_rate;
    if format
        .size
        .iter()
        .any(|n| !(16..=8192).contains(n) || n % 2 != 0)
        || u64::from(format.size[0]) * u64::from(format.size[1]) > 40_000_000
        || !matches!(format.sample_rate, 44_100 | 48_000)
        || rate.num == 0
        || rate.den == 0
        || rate.num > 1_000_000
        || rate.den > 1_000_000
        || rate.num < rate.den
        || u64::from(rate.num) > 120 * u64::from(rate.den)
        || gcd(rate.num, rate.den) != 1
        || (i128::from(TICKS_PER_SECOND) * i128::from(rate.den)) % i128::from(rate.num) != 0
        || end <= Time::ZERO
        || end.ticks() > TICKS_PER_SECOND * 24 * 60 * 60
    {
        return Err(invalid(
            "unsupported current guide format or full take range",
        ));
    }
    Ok(ExportJob {
        captions: CaptionExport::BurnIn,
        mux: MuxOptions {
            container: Container::Mp4,
            fast_start: true,
        },
        fit: OutputFit::Contain,
        // B1 replaces this with its own exclusively owned staging path.
        path: PathBuf::new(),
        range: (Time::ZERO, end),
        size: format.size,
        frame_rate: rate,
        chapters: false,
        kind: ExportKind::Video {
            encoder: "libx264".into(),
            rate: RateControl::Quality(18),
            preset: Some("veryfast".into()),
            keyframe_interval: None,
            audio: Some(AudioSettings {
                encoder: "aac".into(),
                sample_rate: format.sample_rate,
                channels: 2,
                bitrate: Some(192_000),
            }),
            passes: PassMode::Single,
            software_fallback: None,
        },
        mark_synthetic: true,
    })
}

fn decode_key(text: &str) -> io::Result<[u8; 32]> {
    if text.len() != 64
        || !text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(invalid("invalid authored source fingerprint"));
    }
    let mut key = [0; 32];
    for (out, pair) in key.iter_mut().zip(text.as_bytes().as_chunks::<2>().0) {
        let digit = |b: u8| {
            if b.is_ascii_digit() {
                b - b'0'
            } else {
                b - b'a' + 10
            }
        };
        *out = (digit(pair[0]) << 4) | digit(pair[1]);
    }
    Ok(key)
}
fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}
fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
fn check(cancel: &AtomicBool) -> io::Result<()> {
    if cancel.load(Ordering::Acquire) {
        Err(io::Error::from(io::ErrorKind::Interrupted))
    } else {
        Ok(())
    }
}
