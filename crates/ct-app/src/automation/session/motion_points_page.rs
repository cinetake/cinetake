//! Read one current-focus containing clip's requested saved path points only.
use super::*;

impl Session {
    pub(super) fn inspect_clip_motion_points(
        &self,
        app: &EditorApp,
        clip: U64,
        offset: u64,
        limit: u32,
    ) -> Result<Outcome, Failure> {
        if clip.0 == 0 || !(1..=MAX_PAGE).contains(&limit) {
            return Err(Failure::new(
                Code::InvalidRequest,
                "motion point inspection requires a positive saved clip ID and limit1..64",
            ));
        }
        let mut matching = app
            .project()
            .timeline
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .filter(|saved| saved.id.0 == clip.0);
        let saved = matching
            .next()
            .ok_or_else(|| Failure::new(Code::NotFound, "clip is absent from the current focus"))?;
        if matching.next().is_some() {
            return Err(Failure::new(
                Code::InvalidEdit,
                "focused clip identity is ambiguous",
            ));
        }
        let path = saved
            .transform
            .motion_path
            .as_ref()
            .ok_or_else(|| Failure::new(Code::NotFound, "saved motion path is absent"))?;
        let total_count = path.points.len() as u64;
        let slice = usize::try_from(offset)
            .ok()
            .and_then(|start| path.points.get(start..))
            .unwrap_or(&[]);
        let points: Vec<_> = slice
            .iter()
            .take(limit as usize)
            .enumerate()
            .map(|(index, point)| {
                Ok(ClipMotionPointInfo {
                    index: U64(offset.checked_add(index as u64).ok_or_else(|| {
                        Failure::new(
                            Code::ResourceLimit,
                            "motion point index cannot be represented",
                        )
                    })?),
                    point: point.map(ClipPoseValue::from_saved),
                })
            })
            .collect::<Result<_, Failure>>()?;
        let next_offset = offset
            .checked_add(points.len() as u64)
            .filter(|next| *next < total_count)
            .map(U64);
        Ok(Outcome::ClipMotionPointsInfo {
            inspection: ClipMotionPointsInspection {
                document: self.document_ref(app),
                clip,
                total_count: U64(total_count),
                points,
                next_offset,
            },
        })
    }
}

#[cfg(test)]
#[path = "motion_points_page/tests.rs"]
mod tests;
