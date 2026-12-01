//! Immutable bounded journal replay and no-clobber publication.
use super::types::{Entry, Header};
use super::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

fn hash(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    sequence: u64,
    sha256: [u8; 32],
}

pub(super) struct PreparedEntry {
    next: State,
    bytes: Vec<u8>,
    digest: [u8; 32],
    receipt: Vec<u8>,
    new_bytes: u64,
}

impl Session {
    /// An existing, explicitly selected empty local directory is required.
    /// Failure preserves partial initialization; it is never silently reset.
    pub(crate) fn initialize(path: &Path, plan: &Plan, cancel: &AtomicBool) -> io::Result<Self> {
        validate::plan(plan, cancel)?;
        let mut pins = files::pins(path)?;
        let root = path.canonicalize()?;
        if fs::read_dir(&root)?.next().transpose()?.is_some() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "take session directory is not empty",
            ));
        }
        let session_id = files::new_id()?;
        let header = Header {
            format: FORMAT.into(),
            version: 1,
            session_id,
            plan: plan.clone(),
        };
        let encoded = files::encoded(&header)?;
        if encoded.len() as u64 > validate::MAX_ENTRY {
            return Err(invalid("session header exceeds byte bound"));
        }
        check(cancel)?;
        let lease = files::lease(&root.join(LEASE), true)?;
        for name in ["events", "takes", "renders"] {
            fs::create_dir(root.join(name))?;
            pins.extend(files::pins(&root.join(name))?);
        }
        files::write_new(&root.join(HEADER), &encoded, cancel)?;
        Self::load(root, pins, lease, cancel)
    }

    pub(crate) fn open(path: &Path, cancel: &AtomicBool) -> io::Result<Self> {
        check(cancel)?;
        let mut pins = files::pins(path)?;
        let root = path.canonicalize()?;
        let lease = files::lease(&root.join(LEASE), false)?;
        for name in ["events", "takes", "renders"] {
            pins.extend(files::pins(&root.join(name))?);
        }
        Self::load(root, pins, lease, cancel)
    }

    fn load(
        root: PathBuf,
        mut pins: Vec<File>,
        lease: File,
        cancel: &AtomicBool,
    ) -> io::Result<Self> {
        let (header, bytes, file) =
            files::read::<Header>(&root.join(HEADER), validate::MAX_ENTRY, cancel)?;
        if header.format != FORMAT
            || header.version != 1
            || header.session_id.len() != 32
            || !header
                .session_id
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(invalid("unrecognized take session header"));
        }
        validate::plan(&header.plan, cancel)?;
        let mut session = Self {
            root,
            state: State {
                session_id: header.session_id,
                sequence: 0,
                plan: header.plan,
                takes: Vec::new(),
                pending: None,
                publications: Vec::new(),
            },
            head: hash(&bytes),
            journal_bytes: bytes.len() as u64,
            poisoned: false,
            _lease: lease,
            _directories: Vec::new(),
            _immutable: vec![file],
            #[cfg(test)]
            fail_after_event: false,
        };
        let names = session.event_names()?;
        for (sequence, flags) in names {
            check(cancel)?;
            if sequence != session.state.sequence + 1 || flags != 3 {
                return Err(invalid("partial or missing take session history"));
            }
            let remaining = validate::MAX_LEDGER.saturating_sub(session.journal_bytes);
            let (entry, bytes, file) = files::read::<Entry>(
                &session.event_path(sequence, false),
                remaining.min(validate::MAX_ENTRY),
                cancel,
            )?;
            let (receipt, receipt_bytes, receipt_file) =
                files::read::<Receipt>(&session.event_path(sequence, true), 512, cancel)?;
            let digest = hash(&bytes);
            if entry.sequence != sequence
                || entry.previous != session.head
                || receipt.sequence != sequence
                || receipt.sha256 != digest
            {
                return Err(invalid("take session history identity changed"));
            }
            state::apply(&mut session.state, &entry.event, cancel)?;
            session.head = digest;
            session.journal_bytes += bytes.len() as u64 + receipt_bytes.len() as u64;
            if session.journal_bytes > validate::MAX_LEDGER {
                return Err(invalid("take session journal exceeds total byte bound"));
            }
            session._immutable.extend([file, receipt_file]);
        }
        session.check_root_entries()?;
        let expected: BTreeSet<_> = session.state.takes.iter().map(|t| t.id.as_str()).collect();
        let mut actual = BTreeSet::new();
        for entry in fs::read_dir(session.root.join("takes"))? {
            check(cancel)?;
            let entry = entry?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| invalid("unrecognized take directory"))?;
            if !expected.contains(name.as_str()) {
                return Err(invalid(
                    "unrecorded take directory is preserved; session refuses",
                ));
            }
            actual.insert(name);
        }
        if actual.len() != expected.len() {
            return Err(invalid("reserved take workspace is missing"));
        }
        for take in &session.state.takes {
            let paths = session.take_paths(&take.id);
            pins.extend(files::pins(&paths.directory)?);
            pins.extend(files::pins(&paths.recordings)?);
            if take.completed {
                drop(files::plain(&paths.project)?);
            }
        }
        session._directories = pins;
        Ok(session)
    }

    pub(super) fn prepare_event(
        &self,
        event: Event,
        cancel: &AtomicBool,
    ) -> io::Result<PreparedEntry> {
        self.healthy()?;
        check(cancel)?;
        let finishing = matches!(&event, Event::PublicationFinished { .. });
        let needs_finish_slot = self.state.pending.is_some() && !finishing
            || matches!(&event, Event::PublicationPending { .. });
        let limit = validate::MAX_EVENTS - u64::from(needs_finish_slot);
        if self.state.sequence >= limit {
            return Err(invalid("session event bound reached"));
        }
        let mut next = self.state.clone();
        state::apply(&mut next, &event, cancel)?;
        let entry = Entry {
            sequence: next.sequence,
            previous: self.head,
            event,
        };
        let bytes = files::encoded(&entry)?;
        let digest = hash(&bytes);
        let receipt = files::encoded(&Receipt {
            sequence: next.sequence,
            sha256: digest,
        })?;
        let new_bytes = self.journal_bytes + bytes.len() as u64 + receipt.len() as u64;
        let byte_limit = validate::MAX_LEDGER - if next.pending.is_some() { 1024 } else { 0 };
        if bytes.len() as u64 > validate::MAX_ENTRY || new_bytes > byte_limit {
            return Err(invalid("session journal byte bound reached"));
        }
        Ok(PreparedEntry {
            next,
            bytes,
            digest,
            receipt,
            new_bytes,
        })
    }

    pub(super) fn append(&mut self, event: Event, cancel: &AtomicBool) -> io::Result<()> {
        let PreparedEntry {
            next,
            bytes,
            digest,
            receipt,
            new_bytes,
        } = self.prepare_event(event, cancel)?;
        let path = self.event_path(next.sequence, false);
        let receipt_path = self.event_path(next.sequence, true);
        // After publishing the event, finish its corroborating receipt even if
        // cancellation arrives. A partial failure poisons this lease and reopens
        // only as a refusal; it must never become an undocumented rollback.
        let result = (|| {
            files::write_new(&path, &bytes, cancel)?;
            #[cfg(test)]
            if self.fail_after_event {
                return Err(io::Error::other(
                    "injected interruption after immutable event publication",
                ));
            }
            files::write_new(&receipt_path, &receipt, &AtomicBool::new(false))?;
            let (_, checked, event_pin) =
                files::read::<Entry>(&path, validate::MAX_ENTRY, &AtomicBool::new(false))?;
            let (_, checked_receipt, receipt_pin) =
                files::read::<Receipt>(&receipt_path, 512, &AtomicBool::new(false))?;
            if checked != bytes || checked_receipt != receipt {
                return Err(invalid("new session event changed before pinning"));
            }
            self._immutable.extend([event_pin, receipt_pin]);
            Ok(())
        })();
        if result.is_err() {
            self.poisoned = true;
        }
        result?;
        self.state = next;
        self.head = digest;
        self.journal_bytes = new_bytes;
        Ok(())
    }
    pub(super) fn healthy(&self) -> io::Result<()> {
        if self.poisoned {
            return Err(invalid(
                "session has a partial operation; close and inspect before reopening",
            ));
        }
        self.check_root_entries()?;
        let names = self.event_names()?;
        if names.len() as u64 != self.state.sequence
            || names.iter().any(|(sequence, flags)| {
                *sequence == 0 || *sequence > self.state.sequence || *flags != 3
            })
        {
            return Err(invalid("session history changed outside its lease"));
        }
        Ok(())
    }
    pub(super) fn event_path(&self, sequence: u64, receipt: bool) -> PathBuf {
        self.root.join("events").join(format!(
            "{sequence:016x}.{}.json",
            if receipt { "receipt" } else { "event" }
        ))
    }
    fn event_names(&self) -> io::Result<BTreeMap<u64, u8>> {
        let mut names = BTreeMap::new();
        for entry in fs::read_dir(self.root.join("events"))? {
            let entry = entry?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| invalid("unknown session event entry"))?;
            let (number, flag) = if let Some(number) = name.strip_suffix(".event.json") {
                (number, 1)
            } else if let Some(number) = name.strip_suffix(".receipt.json") {
                (number, 2)
            } else {
                return Err(invalid(
                    "unknown or partial session event entry is preserved",
                ));
            };
            if number.len() != 16
                || !number
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            {
                return Err(invalid("noncanonical session event name"));
            }
            let sequence =
                u64::from_str_radix(number, 16).map_err(|_| invalid("invalid session sequence"))?;
            if sequence == 0 || sequence > validate::MAX_EVENTS {
                return Err(invalid("session event count exceeds bound"));
            }
            let flags = names.entry(sequence).or_insert(0);
            if *flags & flag != 0 {
                return Err(invalid("duplicate session event"));
            }
            *flags |= flag;
        }
        Ok(names)
    }
    fn check_root_entries(&self) -> io::Result<()> {
        let expected = BTreeSet::from([HEADER, LEASE, "events", "takes", "renders"]);
        let mut actual = BTreeSet::new();
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            actual.insert(
                entry
                    .file_name()
                    .into_string()
                    .map_err(|_| invalid("unknown session root entry"))?,
            );
        }
        if actual.len() != expected.len()
            || actual.iter().any(|name| !expected.contains(name.as_str()))
        {
            return Err(invalid(
                "session root has missing or unknown entries; contents are preserved",
            ));
        }
        Ok(())
    }
}
