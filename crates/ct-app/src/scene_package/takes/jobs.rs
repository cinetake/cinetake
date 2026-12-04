//! Owned worker operations. A session lease and every source/render input stay
//! owned through completion; only the controller adopts the resulting UI state.
use super::{admission, input::RetainedProject, package, panel, render, session};
use crate::scene_package::{manifest, publication, store::Store};
use ct_model::Project;
use std::{
    io,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

pub(super) struct CurrentProject {
    pub take_id: String,
    pub project: Project,
}
pub(super) struct Row {
    pub take_id: String,
    pub evaluated: render::PreparedTake,
    _input: RetainedProject,
}
pub(super) struct Batch {
    pub rows: Vec<Row>,
    pub plan: session::PublicationPlan,
    pub package: package::Prepared,
    pub inventory: Vec<panel::InventoryFile>,
}
impl Batch {
    pub fn verify(&self, cancel: &AtomicBool) -> io::Result<()> {
        for row in &self.rows {
            row._input.verify(cancel)?;
            row.evaluated.verify(cancel)?;
        }
        check(cancel)
    }
}

pub(super) fn open(
    path: PathBuf,
    new: Option<session::Plan>,
    cancel: &AtomicBool,
) -> io::Result<session::Session> {
    let session = if let Some(plan) = new {
        admission::validate_plan(&plan)?;
        let session = session::Session::initialize(&path, &plan, cancel)?;
        Store::initialize(&session.renders_path())?;
        session
    } else {
        let session = session::Session::open(&path, cancel)?;
        admission::validate_plan(&session.snapshot().plan)?;
        Store::open(&session.renders_path())?;
        session
    };
    check(cancel)?;
    Ok(session)
}

pub(super) fn prepare(
    session: &session::Session,
    current: Option<CurrentProject>,
    form: &panel::ExportForm,
    gpu: Arc<ct_render::GpuContext>,
    language: ct_i18n::Language,
    cancel: &AtomicBool,
    progress: impl Fn(u64, u64) + Sync,
) -> io::Result<Batch> {
    admission::validate_plan(&session.snapshot().plan)?;
    if session.snapshot().pending.is_some() {
        return Err(invalid(
            "resolve the previous pending publication before preparing new output",
        ));
    }
    let takes = session
        .snapshot()
        .takes
        .iter()
        .filter(|t| t.completed && t.kept)
        .cloned()
        .collect::<Vec<_>>();
    if takes.is_empty() || takes.len() > package::MAX_TAKES {
        return Err(invalid(
            "no completed kept takes, or package take limit exceeded",
        ));
    }
    let mut rows = Vec::with_capacity(takes.len());
    let mut total_json = 0usize;
    let format = canvas_format(&session.snapshot().plan.canvas);
    for (index, take) in takes.iter().enumerate() {
        check(cancel)?;
        progress(index as u64, takes.len() as u64);
        let paths = session.paths(&take.id)?;
        let retained = RetainedProject::open(&paths.project, cancel)?;
        let project = current
            .as_ref()
            .filter(|current| current.take_id == take.id)
            .map_or_else(
                || retained.project().clone(),
                |current| current.project.clone(),
            );
        super::input::require_finite(&project)?;
        total_json = total_json
            .checked_add(project.to_json(None).map_err(io::Error::other)?.len())
            .ok_or_else(|| invalid("take snapshot size overflow"))?;
        if total_json > 256 * 1024 * 1024 {
            return Err(invalid("combined take snapshot JSON exceeds256MiB"));
        }
        let known = take
            .versions
            .iter()
            .map(|version| {
                let metadata = serde_json::from_value(version.content.metadata.clone())
                    .map_err(io::Error::other)?;
                Ok((
                    version.version,
                    render::Known {
                        render_key: version.content.render_key,
                        sha256: version.content.sha256,
                        bytes: version.content.bytes,
                        metadata,
                    },
                ))
            })
            .collect::<io::Result<Vec<_>>>()?;
        let evaluated = render::prepare(
            project,
            |key| {
                let Some(version) = session.known_content(&take.id, key)? else {
                    return Ok(None);
                };
                let value = known
                    .iter()
                    .find(|(number, _)| *number == version.version)
                    .ok_or_else(|| invalid("known source has no validated content record"))?;
                Ok(Some(value.1.clone()))
            },
            format,
            session.renders_path(),
            gpu.clone(),
            language,
            cancel,
            |_| progress(index as u64, takes.len() as u64),
        )?;
        // Malformed known receipts must never turn into an unknown-source render.
        for version in &take.versions {
            if version.source_keys.contains(&evaluated.source_key) {
                let _: manifest::RecordingMetadata =
                    serde_json::from_value(version.content.metadata.clone())
                        .map_err(io::Error::other)?;
            }
        }
        rows.push(Row {
            take_id: take.id.clone(),
            evaluated,
            _input: retained,
        });
    }
    progress(takes.len() as u64, takes.len() as u64);
    package_batch(session, rows, form, cancel)
}

pub(super) fn repackage(
    session: &session::Session,
    batch: Batch,
    form: &panel::ExportForm,
    cancel: &AtomicBool,
) -> io::Result<Batch> {
    batch.verify(cancel)?;
    package_batch(session, batch.rows, form, cancel)
}

fn package_batch(
    session: &session::Session,
    rows: Vec<Row>,
    form: &panel::ExportForm,
    cancel: &AtomicBool,
) -> io::Result<Batch> {
    let mut inputs = Vec::with_capacity(rows.len());
    for row in &rows {
        let media = row.evaluated.artifact.metadata();
        let hash = package::content_hash(row.evaluated.artifact.sha256());
        let take = session
            .snapshot()
            .takes
            .iter()
            .find(|t| t.id == row.take_id)
            .ok_or_else(|| invalid("take disappeared before outgoing review"))?;
        // If an evaluated candidate equals an older content hash, use that exact
        // earlier stored file/receipt, not the newly encoded duplicate.
        let content = if let Some(known) = take
            .versions
            .iter()
            .find(|v| v.content.content_hash == hash)
        {
            known.content.clone()
        } else {
            session::RenderedContent {
                content_hash: hash,
                render_key: row.evaluated.render_key,
                sha256: row.evaluated.artifact.sha256(),
                bytes: row.evaluated.artifact.bytes(),
                canvas: session::Canvas {
                    width: media.width,
                    height: media.height,
                    frame_num: media.frame_rate.num,
                    frame_den: media.frame_rate.den,
                    sample_rate: media
                        .audio_streams
                        .first()
                        .ok_or_else(|| invalid("take audio missing"))?
                        .sample_rate,
                },
                metadata: serde_json::to_value(media).map_err(io::Error::other)?,
            }
        };
        inputs.push(session::ContentInput {
            take_id: row.take_id.clone(),
            source_key: row.evaluated.source_key,
            content,
        });
    }
    let plan = session.plan_publication(inputs, cancel)?;
    let store = Store::open(&session.renders_path())?;
    let mut outgoing = Vec::with_capacity(plan.items.len());
    for item in &plan.items {
        check(cancel)?;
        let row = rows
            .iter()
            .find(|row| row.take_id == item.input.take_id)
            .ok_or_else(|| invalid("outgoing take guard is missing"))?;
        let artifact = if row.evaluated.render_key == item.input.content.render_key {
            row.evaluated.copy_artifact(cancel)?
        } else {
            store
                .lookup(&item.input.content.render_key, cancel)?
                .ok_or_else(|| invalid("known outgoing render is missing"))?
        };
        if artifact.sha256() != item.input.content.sha256
            || artifact.bytes() != item.input.content.bytes
            || serde_json::to_value(artifact.metadata()).map_err(io::Error::other)?
                != item.input.content.metadata
        {
            return Err(invalid("known outgoing render changed"));
        }
        outgoing.push(package::Take {
            assignment: package::Assignment {
                id: item.input.take_id.clone(),
                shot_id: item.shot_id.clone(),
                shot_revision: item.shot_revision.clone(),
                number: item.number,
                version: item.version,
                preferred: item.preferred,
                recorded_at: item.recorded_at.clone(),
            },
            artifact,
            rights: rights(form),
            provenance: publication::render_provenance(
                provenance(form),
                &row.evaluated.presentation.synthetic_reasons,
            ),
            license: form
                .attach_license
                .then(|| form.license_text.as_bytes().to_vec()),
        });
    }
    let (id, created_at) = publication::identity()?;
    let package = package::prepare(
        package::Spec {
            package_id: id,
            created_at,
            generator_name: ct_brand::APP_NAME.into(),
            generator_version: ct_brand::APP_VERSION.into(),
            language: language(form),
            based_on: package::BasedOn {
                package_id: plan.based_on.package_id.clone(),
                project_ref: plan.based_on.project_ref.clone(),
                revision: plan.based_on.revision.clone(),
            },
        },
        outgoing,
    )?;
    for summary in package.summaries() {
        let planned = plan
            .items
            .iter()
            .find(|i| i.input.take_id == summary.assignment.id)
            .ok_or_else(|| invalid("package take absent from reviewed plan"))?;
        if summary.content_hash != planned.input.content.content_hash
            || summary.media.sha256 != planned.input.content.sha256
        {
            return Err(invalid("package differs from the reviewed content version"));
        }
    }
    let manifest: serde_json::Value =
        serde_json::from_slice(package.manifest_bytes()).map_err(io::Error::other)?;
    let mut inventory = manifest["files"]
        .as_array()
        .ok_or_else(|| invalid("owned package inventory missing"))?
        .iter()
        .map(|file| {
            Ok(panel::InventoryFile {
                path: file["path"]
                    .as_str()
                    .ok_or_else(|| invalid("owned package path"))?
                    .into(),
                bytes: file["bytes"]
                    .as_u64()
                    .ok_or_else(|| invalid("owned package size"))?,
                sha256: file["sha256"]
                    .as_str()
                    .ok_or_else(|| invalid("owned package digest"))?
                    .into(),
            })
        })
        .collect::<io::Result<Vec<_>>>()?;
    inventory.push(panel::InventoryFile {
        path: "manifest.json".into(),
        bytes: package.manifest_bytes().len() as u64,
        sha256: package
            .manifest_sha256()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
    });
    Ok(Batch {
        rows,
        plan,
        package,
        inventory,
    })
}

pub(super) struct PublishResult {
    pub published: bool,
    pub message: Option<String>,
}
pub(super) fn publish(
    session: &mut session::Session,
    batch: &mut Batch,
    path: PathBuf,
    cancel: &AtomicBool,
) -> PublishResult {
    let preflight = (|| {
        batch.verify(cancel)?;
        let same = session.plan_publication(
            batch.plan.items.iter().map(|i| i.input.clone()).collect(),
            cancel,
        )?;
        if same != batch.plan {
            return Err(invalid("session changed after outgoing review"));
        }
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("scenepkg"))
        {
            return Err(invalid("destination must end in .scenepkg"));
        }
        // Parent custody remains held through both the immutable Pending record
        // and actual atomic package publication. No arbitrary source path is read.
        let pins = crate::scene_package::store::pin_destination_parent(&path)?;
        let pending = session.begin_publication(&batch.plan, path.clone(), cancel)?;
        Ok((pending, pins))
    })();
    let (pending, _pins) = match preflight {
        Ok(value) => value,
        Err(error) => {
            return PublishResult {
                published: false,
                message: Some(error.to_string()),
            };
        }
    };
    match package::publish(&path, &mut batch.package, cancel) {
        package::Outcome::Published(receipt) => {
            let result = session.finish_publication(
                &pending.id,
                session::PublicationOutcome::Published {
                    bytes: receipt.archive_bytes,
                    sha256: receipt.archive_sha256,
                },
            );
            PublishResult {
                published: true,
                message: result
                    .err()
                    .map(|e| format!("Package published; durable receipt remains unresolved: {e}")),
            }
        }
        package::Outcome::NotPublished(error) => {
            let finish =
                session.finish_publication(&pending.id, session::PublicationOutcome::NotPublished);
            PublishResult {
                published: false,
                message: Some(finish.err().map_or_else(
                    || error.to_string(),
                    |e| format!("{error}; unresolved receipt: {e}"),
                )),
            }
        }
    }
}

/// Why the form's declarations cannot be written as they stand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DeclarationProblem {
    /// A provenance declaration without the declaring user's name.
    DeclarerMissing,
    /// Anything else the shared manifest rules or the licence attachment refuse.
    Invalid,
}
impl DeclarationProblem {
    pub fn message_key(self) -> &'static str {
        match self {
            Self::DeclarerMissing => "take-session-declarer-required",
            Self::Invalid => "take-session-declarations-invalid",
        }
    }
}

/// Check the declarations exactly as `package_batch` would write them, with the
/// shared manifest rules, before a job renders or packages anything.
pub(super) fn check_declarations(form: &panel::ExportForm) -> Result<(), DeclarationProblem> {
    if form.provenance != panel::Provenance::Unknown && form.declarer.trim().is_empty() {
        return Err(DeclarationProblem::DeclarerMissing);
    }
    if form.attach_license
        && (form.license_text.is_empty() || form.license_text.len() > package::MAX_LICENSE)
    {
        return Err(DeclarationProblem::Invalid);
    }
    manifest::validate_declarations(&rights(form), &provenance(form), language(form).as_deref())
        .map_err(|_| DeclarationProblem::Invalid)
}

/// The form a preparation packages. Declarations the shared rules refuse are
/// never written: the batch takes the neutral defaults instead, while the review
/// keeps the user's own entries and blocks confirmation until they pass.
pub(super) fn packaging_form(form: &panel::ExportForm) -> panel::ExportForm {
    if check_declarations(form).is_ok() {
        return form.clone();
    }
    panel::ExportForm {
        destination: form.destination.clone(),
        rights_source: manifest::Rights::default().source,
        ..Default::default()
    }
}

fn language(form: &panel::ExportForm) -> Option<String> {
    (!form.language.trim().is_empty()).then(|| form.language.trim().to_owned())
}
fn rights(form: &panel::ExportForm) -> manifest::Rights {
    manifest::Rights {
        redistributable: form.redistributable,
        license: form.license.clone(),
        source: form.rights_source.clone(),
        attribution: (!form.attribution.is_empty()).then(|| form.attribution.clone()),
        license_attached: form.attach_license,
    }
}
fn provenance(form: &panel::ExportForm) -> manifest::Provenance {
    let mut result = manifest::Provenance {
        status: match form.provenance {
            panel::Provenance::Unknown => manifest::ProvenanceStatus::Unknown,
            panel::Provenance::DeclaredNonSynthetic => {
                manifest::ProvenanceStatus::DeclaredNonSynthetic
            }
            panel::Provenance::Synthetic => manifest::ProvenanceStatus::Synthetic,
        },
        ..Default::default()
    };
    if form.provenance != panel::Provenance::Unknown {
        result.asserted_by = Some(manifest::Assertion {
            kind: manifest::AssertionKind::User,
            name: form.declarer.clone(),
        });
    }
    if form.provenance == panel::Provenance::Synthetic {
        result.reasons = vec![form.synthetic_reason.clone()];
    }
    result
}
pub(super) fn canvas_format(value: &session::Canvas) -> render::Format {
    render::Format {
        size: [value.width, value.height],
        frame_rate: ct_model::FrameRate::new(value.frame_num, value.frame_den),
        sample_rate: value.sample_rate,
    }
}
fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
fn check(cancel: &AtomicBool) -> io::Result<()> {
    if cancel.load(Ordering::Acquire) {
        Err(io::ErrorKind::Interrupted.into())
    } else {
        Ok(())
    }
}
