use super::super::session::TakeRecord;
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Binding {
    version: u8,
    session_id: String,
    pub take_id: String,
    shot_id: String,
    shot_revision: String,
    number: u64,
    pub project: PathBuf,
    pub output: PathBuf,
}
impl Binding {
    pub(super) fn new(
        session: &Session,
        take: &TakeRecord,
        output: &Path,
        project: &Path,
    ) -> io::Result<Self> {
        let paths = session.paths(&take.id)?;
        if project != paths.project
            || output.parent() != Some(paths.recordings.as_path())
            || output.file_name().is_none()
            || output.extension().is_none_or(|e| e != "mkv")
            || output.components().any(|c| {
                matches!(
                    c,
                    std::path::Component::ParentDir | std::path::Component::CurDir
                )
            })
        {
            return Err(invalid(
                "recording intent must name the exact reserved workspace and direct MKV output",
            ));
        }
        Ok(Self {
            version: 1,
            session_id: session.snapshot().session_id.clone(),
            take_id: take.id.clone(),
            shot_id: take.shot_id.clone(),
            shot_revision: take.shot_revision.clone(),
            number: take.number,
            project: project.into(),
            output: output.into(),
        })
    }
    pub(super) fn validate(&self, session: &Session) -> io::Result<()> {
        let current = take(session, &self.take_id, true)?;
        if self != &Self::new(session, current, &self.output, &self.project)? {
            return Err(invalid(
                "recording intent does not belong to this reserved take",
            ));
        }
        Ok(())
    }
}

pub(super) fn take<'a>(
    session: &'a Session,
    id: &str,
    started: bool,
) -> io::Result<&'a TakeRecord> {
    let take = session
        .snapshot()
        .takes
        .iter()
        .find(|t| t.id == id)
        .ok_or_else(|| invalid("unknown guided take"))?;
    if take.completed
        || !take.kept
        || session.snapshot().pending.is_some()
        || (started && take.recorded_at.is_none())
    {
        return Err(invalid(
            "recovery requires a kept incomplete take with its original recorded start",
        ));
    }
    Ok(take)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Custody {
    binding: Binding,
    pub registry_id: String,
}
impl Custody {
    pub(super) fn new(binding: &Binding, registry_id: &str) -> io::Result<Self> {
        if registry_id.is_empty()
            || registry_id.len() > 128
            || !registry_id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
        {
            return Err(invalid("managed recording identifier is invalid"));
        }
        Ok(Self {
            binding: binding.clone(),
            registry_id: registry_id.into(),
        })
    }
    pub(super) fn validate(&self, binding: &Binding) -> io::Result<()> {
        if self != &Self::new(binding, &self.registry_id)? {
            return Err(invalid("managed recovery custody belongs to another take"));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ResourceReceipt {
    custody: Custody,
    records: Vec<files::Record>,
}
pub(super) struct Resources {
    pub receipt: ResourceReceipt,
    pins: Vec<files::Pinned>,
}
impl Resources {
    pub(super) fn capture(
        binding: &Binding,
        custody: &Custody,
        recording: &PublishedRecording,
        cancel: &AtomicBool,
    ) -> io::Result<Self> {
        if recording.session.id() != custody.registry_id {
            return Err(invalid(
                "recovery publication has different managed custody",
            ));
        }
        let directory = binding
            .output
            .parent()
            .ok_or_else(|| invalid("missing output parent"))?;
        let paths = std::iter::once(&recording.path)
            .chain(recording.webcam.iter())
            .chain(recording.cursor_path.iter());
        let mut pins = Vec::new();
        for path in paths {
            if path.parent() != Some(directory)
                || pins
                    .iter()
                    .any(|p: &files::Pinned| p.record().path == *path)
            {
                return Err(invalid(
                    "recovered files must be distinct direct children of the assigned recording directory",
                ));
            }
            pins.push(files::Pinned::open(path, cancel)?);
        }
        let receipt = ResourceReceipt {
            custody: custody.clone(),
            records: pins.iter().map(files::Pinned::record).collect(),
        };
        Ok(Self { receipt, pins })
    }
    pub(super) fn verify(&mut self, cancel: &AtomicBool) -> io::Result<()> {
        for pin in &mut self.pins {
            pin.verify(cancel)?;
        }
        Ok(())
    }
    pub(super) fn validate_names(&self) -> io::Result<()> {
        for pin in &self.pins {
            pin.validate_name()?;
        }
        Ok(())
    }
}
