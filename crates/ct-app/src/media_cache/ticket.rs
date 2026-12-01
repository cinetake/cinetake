use super::{CacheConfig, Configuration, MediaCache, revision};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
};

/// One explicit refresh, shared by all streams and exact-path aliases.
#[derive(Clone)]
pub struct RefreshTicket(Arc<State>);

struct State {
    path: PathBuf,
    current: AtomicBool,
    prepared: Mutex<Preparation>,
}

#[derive(Default)]
enum Preparation {
    #[default]
    Pending,
    Failed(Identity),
    Ready {
        identity: Identity,
        token: String,
    },
}

struct Identity {
    owner: Weak<Mutex<Configuration>>,
    epoch: u64,
    source: PathBuf,
}

impl Identity {
    fn matches(&self, cache: &MediaCache, epoch: u64, source: &Path) -> bool {
        self.owner.ptr_eq(&Arc::downgrade(&cache.config))
            && self.epoch == epoch
            && self.source == source
    }
}

/// Only an explicit Generate can retry a failed, unpublished preparation.
#[derive(Clone, Copy)]
pub(super) enum Policy<'a> {
    Observe,
    Explicit {
        epoch: u64,
        cancel: &'a dyn Fn() -> bool,
    },
}

impl Policy<'_> {
    pub(super) fn valid(self, cache: &MediaCache, epoch: u64) -> bool {
        match self {
            Self::Observe => true,
            Self::Explicit {
                epoch: expected,
                cancel,
            } => expected == epoch && cache.is_current(epoch) && !cancel(),
        }
    }
}

#[derive(Default)]
pub(super) struct Tickets(Mutex<HashMap<PathBuf, Weak<State>>>);

impl Tickets {
    pub(super) fn create(&self, path: &Path) -> RefreshTicket {
        let state = Arc::new(State {
            path: path.to_owned(),
            current: AtomicBool::new(true),
            prepared: Mutex::default(),
        });
        let mut tickets = self.0.lock().unwrap_or_else(|error| error.into_inner());
        tickets.retain(|_, state| state.strong_count() != 0);
        if let Some(old) = tickets
            .insert(path.to_owned(), Arc::downgrade(&state))
            .and_then(|old| old.upgrade())
        {
            old.current.store(false, Ordering::Release);
        }
        RefreshTicket(state)
    }
}

impl RefreshTicket {
    pub(crate) fn is_current(&self) -> bool {
        self.0.current.load(Ordering::Acquire)
    }

    /// Identity comparison only; never prepares or renews a source revision.
    pub(crate) fn same_authority(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    pub(super) fn token(
        &self,
        cache: &MediaCache,
        epoch: u64,
        config: &CacheConfig,
        path: &Path,
        source: &Path,
        policy: Policy<'_>,
    ) -> Option<String> {
        if self.0.path != path || !self.0.current.load(Ordering::Acquire) {
            return None;
        }
        let mut prepared = self.0.prepared.lock().ok()?;
        if !policy.valid(cache, epoch) || !self.is_current() {
            return None;
        }
        let attempt = match &*prepared {
            Preparation::Pending => true,
            Preparation::Failed(identity) => {
                matches!(policy, Policy::Explicit { .. }) && identity.matches(cache, epoch, source)
            }
            Preparation::Ready { .. } => false,
        };
        if attempt {
            // Only worker threads acquire this mutex or perform the preparation.
            // The UI supersedes a ticket with an atomic store and never waits here.
            let identity = Identity {
                owner: Arc::downgrade(&cache.config),
                epoch,
                source: source.to_owned(),
            };
            *prepared = Preparation::Failed(identity);
            let _writer = cache.writes.lock().ok()?;
            if !self.is_current() || !cache.is_current(epoch) || !policy.valid(cache, epoch) {
                return None;
            }
            // Ordinary refresh jobs retain their admitted-rotation semantics.
            // Explicit work rechecks cancellation and ownership after every wait
            // and before destructive admission/publication inside revision_token.
            let valid = || match policy {
                Policy::Observe => true,
                Policy::Explicit { .. } => self.is_current() && policy.valid(cache, epoch),
            };
            let (token, changed) = cache.revision_token(config, source, true, &valid)?;
            let Preparation::Failed(identity) = std::mem::take(&mut *prepared) else {
                unreachable!("only a new attempt can publish")
            };
            *prepared = Preparation::Ready { identity, token };
            // Publication is irrevocable authority even if subsequent pruning,
            // cancellation or marker verification prevents this call from using it.
            let Preparation::Ready { token, .. } = &*prepared else {
                unreachable!()
            };
            cache.finish_revision(config, source, token, changed, &valid)?;
        }
        let Preparation::Ready { identity, token } = &*prepared else {
            return None;
        };
        if !identity.matches(cache, epoch, source)
            || !cache.is_current(epoch)
            || !policy.valid(cache, epoch)
            || !self.is_current()
            || revision::current(config, source).ok().flatten().as_ref() != Some(token)
        {
            return None;
        }
        Some(token.clone())
    }
}
