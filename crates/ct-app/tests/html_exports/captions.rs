//! Real generated Soft-caption delivery; clocks are literals, not collector output.
use super::*;
use ct_engine::captions::CaptionExport;
use ct_model::{Clip, ClipSource, Group, Project, Speed, Timeline};

#[path = "captions/browser.rs"]
mod browser;
#[path = "captions/cli.rs"]
mod cli;
#[path = "captions/fixture.rs"]
mod fixture;
#[path = "captions/native.rs"]
mod native;

use fixture::{caption_options, caption_project, expected_range, package};
