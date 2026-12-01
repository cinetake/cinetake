//! Shared complete model contexts, without sharing native/DSP histories.
use std::collections::BTreeMap;
use std::sync::Arc;

use ct_model::ClipId;

use super::execution::LocalContext;
use super::{ExecutionError, ScopeManifest, SourceKey};

pub(crate) struct ContextPool {
    owner: Arc<ScopeManifest>,
    contexts: BTreeMap<Vec<ClipId>, LocalContext>,
}

impl ContextPool {
    pub fn new(owner: Arc<ScopeManifest>) -> Self {
        Self {
            owner,
            contexts: BTreeMap::new(),
        }
    }

    pub fn get(&mut self, key: &SourceKey) -> Result<&LocalContext, ExecutionError> {
        let path = match key {
            SourceKey::Composition => &[][..],
            SourceKey::LocalTrack { scope, .. } => scope.as_slice(),
        };
        Ok(match self.contexts.entry(path.to_vec()) {
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(LocalContext::new(self.owner.clone(), key)?)
            }
        })
    }
}
