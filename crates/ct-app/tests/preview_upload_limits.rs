//! Real generated media over the public Preview API; no audio hardware or user data.
#[path = "preview_upload_limits/additional.rs"]
mod additional;
#[path = "preview_upload_limits/fixture.rs"]
mod fixture;
#[path = "../../../tools/test_support/preview_limit.rs"]
mod generated;
#[path = "preview_upload_limits/native.rs"]
mod native;
