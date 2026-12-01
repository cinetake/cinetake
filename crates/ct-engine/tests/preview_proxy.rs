//! Actual preview proxy routing; generated media and manual output only.

#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;
#[path = "preview_proxy/fixture.rs"]
mod fixture;
#[path = "preview_proxy/identity.rs"]
mod identity;
#[path = "preview_proxy/player.rs"]
mod player;
#[path = "preview_proxy/timeline.rs"]
mod timeline;

use ct_engine::preview_sources::PreviewProxy;
#[path = "preview_proxy/project.rs"]
mod project;

#[path = "preview_proxy/failures.rs"]
mod failures;
