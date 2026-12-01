//! Audited Windows x64 helper identity. Missing identity always refuses launch.
pub(super) const HELPER_SHA256: Option<&str> =
    Some("976dcbbebb846345290b874c2f191e306322e66c4298c0e78c4b6b370ff12ad8");
pub(super) const HELPER_BYTES: Option<u64> = Some(1700864);
pub(super) const BUILD_ID: &str =
    "5c31ffdc53deb466d980e9ac624d29b2cecb92c0cc77e93a06c4b6174490774c";

/// Separate VAD-island helper. Never substituted for the R4 binary.
pub(super) mod turbo {
    pub(crate) const HELPER_SHA256: Option<&str> =
        Some("d2ec401aa10185ae065558c0d9c405b754d8b4d7705d65c1d2fb432e52534439");
    pub(crate) const HELPER_BYTES: Option<u64> = Some(1_701_888);
    pub(crate) const BUILD_ID: &str =
        "237320112dfe3ee12e1a188f302ed0b13fb5a36101d01ba6e3cfabebda38bc1a";
}
