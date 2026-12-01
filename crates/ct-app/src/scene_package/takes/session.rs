//! Explicit local take sessions; independent from project format and settings.
//!
//! Immutable hash-chained events have separate immutable receipts. Missing,
//! conflicting or partial history refuses without deleting anything. This is
//! local integrity, not authentication or recovery after deliberate removal of
//! every corroborating history copy. A session folder must not be forked into
//! independently edited copies. Only one retained Windows lease may write it.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

mod files;
mod journal;
mod state;
#[cfg(all(test, windows))]
mod tests;
mod types;
mod validate;
use types::Event;
pub(crate) use types::{
    BasedOn, BindingStatus, Canvas, ContentInput, PendingPublication, Plan, PlannedShot,
    PublicationItem, PublicationOutcome, PublicationPlan, PublicationRecord, RenderedContent,
    State, TakePaths, TakeRecord, VersionRecord,
};

const HEADER: &str = "take-session.json";
const LEASE: &str = "take-session.lease";
const FORMAT: &str = "ct-guided-take-session";

fn invalid(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}
fn check(cancel: &AtomicBool) -> io::Result<()> {
    if cancel.load(Ordering::Acquire) {
        Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "take session cancelled",
        ))
    } else {
        Ok(())
    }
}

#[derive(Debug)]
pub(crate) struct Session {
    root: PathBuf,
    state: State,
    head: [u8; 32],
    journal_bytes: u64,
    poisoned: bool,
    _lease: File,
    _directories: Vec<File>,
    _immutable: Vec<File>,
    #[cfg(test)]
    fail_after_event: bool,
}

impl Session {
    pub(crate) fn snapshot(&self) -> &State {
        &self.state
    }
    pub(crate) fn root(&self) -> &Path {
        &self.root
    }
    pub(crate) fn renders_path(&self) -> PathBuf {
        self.root.join("renders")
    }
    pub(crate) fn paths(&self, take_id: &str) -> io::Result<TakePaths> {
        self.healthy()?;
        state::take(&self.state, take_id)?;
        Ok(self.take_paths(take_id))
    }
    fn take_paths(&self, id: &str) -> TakePaths {
        let directory = self.root.join("takes").join(id);
        TakePaths {
            project: directory.join("edit.ctproj"),
            recordings: directory.join("recordings"),
            directory,
        }
    }
    pub(crate) fn binding_status(&self, take_id: &str) -> io::Result<BindingStatus> {
        let take = state::take(&self.state, take_id)?;
        Ok(
            match self
                .state
                .plan
                .shots
                .iter()
                .find(|shot| shot.id == take.shot_id)
            {
                None => BindingStatus::Removed,
                Some(shot) if shot.revision != take.shot_revision => BindingStatus::Revised,
                Some(_) => BindingStatus::Current,
            },
        )
    }

    /// Directory custody and reservation commit finish together once allocation
    /// begins. A late cancellation must explicitly discard the returned take.
    pub(crate) fn reserve(
        &mut self,
        shot_id: &str,
        recorded_at: Option<String>,
        cancel: &AtomicBool,
    ) -> io::Result<TakeRecord> {
        self.healthy()?;
        check(cancel)?;
        if let Some(at) = &recorded_at {
            validate::timestamp(at)?;
        }
        let shot = self
            .state
            .plan
            .shots
            .iter()
            .find(|shot| shot.id == shot_id)
            .ok_or_else(|| invalid("shot absent from current plan"))?;
        let reservation = TakeRecord {
            id: format!("take_{}", files::new_id()?),
            shot_id: shot.id.clone(),
            shot_revision: shot.revision.clone(),
            number: self
                .state
                .takes
                .iter()
                .filter(|t| t.shot_id == shot_id)
                .map(|t| t.number)
                .max()
                .unwrap_or(0)
                + 1,
            recorded_at,
            canvas: self.state.plan.canvas.clone(),
            completed: false,
            kept: true,
            preferred: false,
            versions: Vec::new(),
        };
        let paths = self.take_paths(&reservation.id);
        let event = Event::Reserved {
            take: reservation.clone(),
        };
        self.prepare_event(event.clone(), cancel)?;
        // Do not adopt or delete a colliding directory. No ID has escaped yet.
        fs::create_dir(&paths.directory)?;
        let result = (|| {
            self._directories.extend(files::pins(&paths.directory)?);
            fs::create_dir(&paths.recordings)?;
            self._directories.extend(files::pins(&paths.recordings)?);
            self.append(event, &AtomicBool::new(false))
        })();
        if result.is_err() {
            self.poisoned = true;
        }
        result?;
        Ok(reservation)
    }
    pub(crate) fn mark_started(
        &mut self,
        id: &str,
        at: &str,
        cancel: &AtomicBool,
    ) -> io::Result<bool> {
        self.healthy()?;
        check(cancel)?;
        validate::timestamp(at)?;
        if let Some(previous) = &state::take(&self.state, id)?.recorded_at {
            if previous == at {
                return Ok(false);
            }
            return Err(invalid("take start timestamp is immutable"));
        }
        self.append(
            Event::Started {
                take_id: id.into(),
                recorded_at: at.into(),
            },
            cancel,
        )?;
        Ok(true)
    }
    pub(crate) fn complete(&mut self, id: &str, cancel: &AtomicBool) -> io::Result<bool> {
        self.healthy()?;
        check(cancel)?;
        if state::take(&self.state, id)?.completed {
            return Ok(false);
        }
        drop(files::plain(&self.take_paths(id).project)?);
        self.append(Event::Completed { take_id: id.into() }, cancel)?;
        Ok(true)
    }
    pub(crate) fn discard(&mut self, id: &str, cancel: &AtomicBool) -> io::Result<bool> {
        self.set_kept(id, false, cancel)
    }
    pub(crate) fn restore(&mut self, id: &str, cancel: &AtomicBool) -> io::Result<bool> {
        self.set_kept(id, true, cancel)
    }
    fn set_kept(&mut self, id: &str, kept: bool, cancel: &AtomicBool) -> io::Result<bool> {
        self.healthy()?;
        check(cancel)?;
        if state::take(&self.state, id)?.kept == kept {
            return Ok(false);
        }
        self.append(
            Event::Kept {
                take_id: id.into(),
                kept,
            },
            cancel,
        )?;
        Ok(true)
    }
    pub(crate) fn prefer(&mut self, id: &str, cancel: &AtomicBool) -> io::Result<bool> {
        self.healthy()?;
        check(cancel)?;
        if state::take(&self.state, id)?.preferred {
            return Ok(false);
        }
        self.append(Event::Preferred { take_id: id.into() }, cancel)?;
        Ok(true)
    }
    pub(crate) fn update_plan(&mut self, plan: &Plan, cancel: &AtomicBool) -> io::Result<bool> {
        self.healthy()?;
        validate::plan(plan, cancel)?;
        if plan.project_ref != self.state.plan.project_ref {
            return Err(invalid("plan belongs to a different guided session"));
        }
        if plan.revision == self.state.plan.revision {
            if plan.content_key == self.state.plan.content_key {
                return Ok(false);
            }
            return Err(invalid("same plan revision has conflicting content"));
        }
        self.append(
            Event::PlanUpdated {
                plan: Box::new(plan.clone()),
            },
            cancel,
        )?;
        Ok(true)
    }

    /// Explicitly clear the current preference for this shot in one durable event.
    /// A stale per-take checkbox must first be checked against the current take.
    pub(crate) fn clear_preferred(
        &mut self,
        shot_id: &str,
        cancel: &AtomicBool,
    ) -> io::Result<bool> {
        self.healthy()?;
        check(cancel)?;
        if !self.state.plan.shots.iter().any(|shot| shot.id == shot_id)
            && !self.state.takes.iter().any(|take| take.shot_id == shot_id)
        {
            return Err(invalid("unknown shot identity"));
        }
        if !self
            .state
            .takes
            .iter()
            .any(|take| take.shot_id == shot_id && take.preferred)
        {
            return Ok(false);
        }
        self.append(
            Event::PreferenceCleared {
                shot_id: shot_id.into(),
            },
            cancel,
        )?;
        Ok(true)
    }
    pub(crate) fn known_content(
        &self,
        take_id: &str,
        source_key: &[u8; 32],
    ) -> io::Result<Option<&VersionRecord>> {
        self.healthy()?;
        Ok(state::take(&self.state, take_id)?
            .versions
            .iter()
            .find(|record| record.source_keys.contains(source_key)))
    }
    pub(crate) fn plan_publication(
        &self,
        inputs: Vec<ContentInput>,
        cancel: &AtomicBool,
    ) -> io::Result<PublicationPlan> {
        self.healthy()?;
        state::publication(&self.state, inputs, cancel)
    }
    pub(crate) fn begin_publication(
        &mut self,
        plan: &PublicationPlan,
        destination: PathBuf,
        cancel: &AtomicBool,
    ) -> io::Result<PendingPublication> {
        self.healthy()?;
        let pending = PendingPublication {
            id: state::identity(&self.state, "pub"),
            destination,
            plan: plan.clone(),
        };
        self.append(
            Event::PublicationPending {
                pending: pending.clone(),
            },
            cancel,
        )?;
        Ok(pending)
    }
    /// Record an observed outcome or an explicitly acknowledged uncertainty
    /// resolution. AssumedPublished never certifies that an archive exists.
    /// Never pass NotPublished merely because cancellation was requested or a
    /// destination is now missing. Possibly escaped versions must remain reserved.
    pub(crate) fn finish_publication(
        &mut self,
        id: &str,
        outcome: PublicationOutcome,
    ) -> io::Result<bool> {
        self.healthy()?;
        if let Some(previous) = self.state.publications.iter().find(|p| p.pending.id == id) {
            if previous.outcome == outcome {
                return Ok(false);
            }
            return Err(invalid("publication outcome conflicts with prior receipt"));
        }
        self.append(
            Event::PublicationFinished {
                id: id.into(),
                outcome,
            },
            &AtomicBool::new(false),
        )?;
        Ok(true)
    }
}
