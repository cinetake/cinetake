//! Equal canonical history horizons after source deduplication and mode promotion.

use std::collections::BTreeMap;

use super::{
    AnalysisConfig, MAX_CACHE_BYTES, MAX_SOURCES, ScopeError, ScopeLimits, SourceDemand, SourceKey,
};
use crate::audio_levels::PayloadMode;

impl ScopeLimits {
    /// Limits cover retained evaluator and mirror payload separately, not process
    /// memory. Zero permits no completed history (or no sources, respectively).
    pub fn validate(self) -> Result<(), ScopeError> {
        if self.max_sources > MAX_SOURCES
            || self.evaluator_bytes > MAX_CACHE_BYTES
            || self.mirror_bytes > MAX_CACHE_BYTES
        {
            Err(ScopeError::InvalidLimits)
        } else {
            Ok(())
        }
    }
}

pub(super) fn admit(
    declared: BTreeMap<SourceKey, PayloadMode>,
    limits: ScopeLimits,
) -> Result<Vec<SourceDemand>, ScopeError> {
    let per_bucket = declared.values().try_fold(0usize, |sum, mode| {
        sum.checked_add(mode.bucket_bytes())
            .ok_or(ScopeError::InvalidLimits)
    })?;
    let payload_bytes = limits.evaluator_bytes.min(limits.mirror_bytes);
    let max_buckets = payload_bytes.checked_div(per_bucket).unwrap_or(0);
    // Checked accounting stays explicit even though the hard caps already bound it.
    max_buckets
        .checked_mul(per_bucket)
        .ok_or(ScopeError::InvalidLimits)?;
    declared
        .into_iter()
        .map(|(key, mode)| {
            let config = AnalysisConfig { mode, max_buckets };
            config.validate().map_err(|_| ScopeError::InvalidLimits)?;
            Ok(SourceDemand { key, config })
        })
        .collect()
}
