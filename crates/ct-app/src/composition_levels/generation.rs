use super::*;
use ct_engine::audio_levels::scopes::{ScopeLimits, compatible};

impl CompositionLevels {
    pub fn sync(&mut self, project: &Project, scope: Scope, revision: u64) {
        if self.scope.as_ref() == Some(&scope) && self.revision == Some(revision) {
            return;
        }
        let changed = self.scope.as_ref() != Some(&scope)
            || self
                .manifest
                .as_ref()
                .is_none_or(|owner| !compatible(owner.project(), project));
        self.config = waveform::configuration(project);
        self.scope = Some(scope);
        self.revision = Some(revision);
        self.active = project.uses_audio_levels();
        self.snapshot = Some(Arc::new(project.clone()));
        if changed {
            self.new_generation();
            self.admit();
        }
        if !self.active {
            self.begin_frame();
            self.end_frame();
            self.last_request = Some((Time::ZERO, 0));
        }
    }

    /// Same-path source changes require a fresh manifest, even while inactive.
    pub fn refresh(&mut self) {
        if self.snapshot.is_none() {
            return;
        }
        self.new_generation();
        self.admit();
        if !self.active {
            self.end_frame();
            self.last_request = Some((Time::ZERO, 0));
        }
    }

    /// Retry metadata unchanged, with a new private worker generation. Captured
    /// compatible layout stamps remain valid; source Refresh changes the stamp.
    pub fn retry(&mut self) {
        if !self.can_retry() {
            return;
        }
        self.startup_error = None;
        self.last_error = None;
        self.last_request = None;
        self.submitted = None;
        self.begin_frame();
        self.restart();
    }

    fn admit(&mut self) {
        let Some(snapshot) = self.snapshot.as_ref() else {
            return;
        };
        match ScopeManifest::new(snapshot.clone(), ScopeLimits::default()) {
            Ok(owner) => {
                self.manifest = Some(Arc::new(owner));
                self.admission_error = None;
                self.restart();
            }
            Err(error) => {
                self.admission_error = Some(error);
                // Quarantine the prior metadata in a fresh idle generation. This
                // cancels native work and retires mirrors on the existing actor,
                // without accepting or displaying that old snapshot again.
                if let Some(previous) = self.manifest.take()
                    && let Some(worker) = &self.worker
                    && let Err(error) = worker.replace(previous)
                    && let Status::Failed(error) = waveform::error(error)
                {
                    self.startup_error = Some(error);
                }
            }
        }
    }

    fn restart(&mut self) {
        let Some(owner) = self.manifest.as_ref() else {
            return;
        };
        if self.worker.as_ref().is_some_and(ScopedWorker::is_finished) {
            self.worker = None;
        }
        let result = if let Some(worker) = &self.worker {
            worker.replace(owner.clone())
        } else if self.active {
            ScopedWorker::spawn(owner.clone(), self.repaint.clone())
                .map(|worker| self.worker = Some(worker))
        } else {
            Ok(())
        };
        if let Err(error) = result {
            match waveform::error(error) {
                Status::Failed(error) => self.startup_error = Some(error),
                _ => self.admission_error = Some(ScopeError::SourceUnavailable),
            }
        }
    }
}
