//! Preflight the ordinary video schedule before launching a granted export.

use super::{Code, Failure};
use crate::automation::{protocol::TimelineEndInfo, session::timeline_end};
use ct_engine::export::{ExportJob, checked_video_frame_count};
use ct_model::{FrameRate, Project, Time};

pub(super) fn positive_root_end(project: &Project) -> Result<Time, Failure> {
    match timeline_end::inspect(&project.timeline) {
        TimelineEndInfo::Known { time } if time.0 > 0 => Ok(Time(time.0)),
        _ => Err(Failure::new(
            Code::InvalidEdit,
            "export requires a positive representable root timeline end",
        )),
    }
}

pub(super) fn check(job: &ExportJob) -> Result<(u64, Time), Failure> {
    if job.range.0 != Time::ZERO {
        return Err(invalid_clock());
    }
    schedule(job.range.1, job.frame_rate)
}

fn invalid_clock() -> Failure {
    Failure::new(Code::InvalidEdit, "export frame clock is unrepresentable")
}

pub(super) fn schedule(end: Time, rate: FrameRate) -> Result<(u64, Time), Failure> {
    let count =
        checked_video_frame_count((Time::ZERO, end), rate, true).map_err(|_| invalid_clock())?;
    // The check guarantees a signed frame index and a representable final edge.
    Ok((count, rate.time_of_frame(count as i64)))
}
