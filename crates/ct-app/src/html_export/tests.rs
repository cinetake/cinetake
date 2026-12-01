use super::*;
use std::{
    fs,
    io::Read,
    io::Write,
    sync::atomic::{AtomicBool, Ordering},
};

mod documents;
mod fixture;
mod guards;
mod transactions;

mod captions;
mod scorm;
mod training;
