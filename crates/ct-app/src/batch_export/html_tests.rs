//! Generated queue tests; all native inputs and outputs belong to each fixture.
use super::*;
use crate::export_delivery::Delivery;
use crate::html_export::Progress as DeliveryProgress;
use ct_engine::captions::CaptionExport;
use ct_i18n::Language;
use ct_model::{Clip, ClipSource, FrameRate, Group, Speed, Time, Timeline};
use std::{collections::BTreeMap, io::Read};

mod fixture;
mod native;
mod transactions;
use fixture::*;

mod edge_cases;
mod scorm;
