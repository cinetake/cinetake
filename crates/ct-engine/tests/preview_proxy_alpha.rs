//! Actual alpha preview paths, manual PCM and original-only export.
#[path = "preview_proxy_alpha/fixture.rs"]
mod fixture;
#[path = "../../../tools/test_support/proxy_alpha.rs"]
mod generated;
#[path = "preview_proxy_alpha/player.rs"]
mod player;
#[path = "preview_proxy_alpha/timeline.rs"]
mod timeline;

#[path = "preview_proxy_alpha/fallback.rs"]
mod fallback;
