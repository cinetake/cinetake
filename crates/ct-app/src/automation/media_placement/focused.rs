//! Fresh placement within an already admitted composition, without wrapper growth.
use super::*;
use crate::automation::{focused_scope, protocol::TimelineEndInfo, session::timeline_end};
use ct_model::Timeline;

fn end(at: Time, duration: Time) -> ct_model::EditResult<Time> {
    if at < Time::ZERO || duration < MIN_CLIP_DURATION {
        return Err(EditError::InvalidTime);
    }
    i64::try_from(i128::from(at.ticks()) + i128::from(duration.ticks()))
        .map(Time)
        .map_err(|_| EditError::InvalidTime)
}
fn scope_end(timeline: &Timeline) -> ct_model::EditResult<Time> {
    match timeline_end::inspect(timeline) {
        TimelineEndInfo::Known { time } => Ok(Time(time.0)),
        TimelineEndInfo::Invalid {} => Err(EditError::InvalidTime),
    }
}
fn local_failure(error: EditError) -> Failure {
    Failure::new(
        super::failure(error).code,
        "approved media cannot be placed at this exact focused destination",
    )
}

pub(in crate::automation) struct PreparedFocusedPlacement {
    placement: PreparedPlacement,
    path: Vec<ClipId>,
    scope_end: Time,
}
impl PreparedFocusedPlacement {
    pub(in crate::automation) fn prepare(
        app: &EditorApp,
        item: &MediaItem,
        track: TrackId,
        at: Time,
        audio_override: Option<usize>,
    ) -> Result<Self, Failure> {
        let path = app.doc.editor.path();
        if path.is_empty() {
            return Err(invalid(
                "focused media placement requires an existing open composition",
            ));
        }
        // This bounded raw duration is sufficient to call the shared full-root
        // admission BEFORE old source loops, Timeline validation or clip helpers.
        // The exact ordinary duration and matching source are verified below.
        let duration = if item.info.kind() == Some(MediaKind::Image) {
            DEFAULT_STILL_DURATION
        } else {
            item.info.duration
        };
        let incoming_end = end(at, duration).map_err(local_failure)?;
        focused_scope::admit(&app.root_project().timeline, path, incoming_end)?;
        let current = unique_media(app.root_project(), item.id).map_err(local_failure)?;
        if !same_source(current, item) {
            return Err(Failure::new(
                Code::StaleDocument,
                "the imported source changed",
            ));
        }
        let duration = ordinary_with_audio(current, audio_override).map_err(local_failure)?;
        if end(at, duration).map_err(local_failure)? != incoming_end {
            return Err(invalid(
                "ordinary media timing is not exact for this focused placement",
            ));
        }
        let local = app.project();
        let local_end = scope_end(&local.timeline).map_err(local_failure)?;
        if incoming_end > local_end {
            return Err(invalid(
                "the incoming clip must fit within the existing composition",
            ));
        }
        destination(local, track, at, duration).map_err(local_failure)?;
        local
            .timeline
            .validate()
            .map_err(|_| invalid("the focused timeline is not valid for ordinary insertion"))?;
        let entry = ready(app, current)
            .ok_or_else(|| invalid("the imported source is not ready for ordinary placement"))?;
        let mut incoming = EditorApp::clip_for_media(current, at);
        if let Some(index) = audio_override {
            let ClipSource::Media { audio_stream, .. } = &mut incoming.source else {
                return Err(invalid("ordinary incoming source is not media"));
            };
            *audio_stream = Some(index);
        }
        if incoming.start != at
            || incoming.duration != duration
            || !binding_matches(current, &incoming, audio_override)
        {
            return Err(invalid(
                "ordinary media binding is not exact for this focused placement",
            ));
        }
        Ok(Self {
            placement: PreparedPlacement {
                stamp: Stamp::capture(app),
                media: current.clone(),
                generation: entry.generation(),
                track,
                incoming,
                audio_override,
            },
            path: path.to_vec(),
            scope_end: local_end,
        })
    }
    pub(in crate::automation) fn current(&self, app: &EditorApp) -> bool {
        let p = &self.placement;
        if self.path.is_empty() || self.path != app.doc.editor.path() || !p.stamp.matches(app) {
            return false;
        }
        let Ok(incoming_end) = end(p.incoming.start, p.incoming.duration) else {
            return false;
        };
        if focused_scope::admit(&app.root_project().timeline, &self.path, incoming_end).is_err() {
            return false;
        }
        scope_end(&app.project().timeline)
            .is_ok_and(|end| end == self.scope_end && incoming_end <= end)
            && unique_media(app.root_project(), p.media.id).is_ok_and(|item| {
                same_source(item, &p.media)
                    && ordinary_with_audio(item, p.audio_override)
                        .is_ok_and(|duration| duration == p.incoming.duration)
                    && binding_matches(item, &p.incoming, p.audio_override)
                    && ready(app, item).is_some_and(|entry| entry.generation() == p.generation)
            })
            && destination(
                app.project(),
                p.track,
                p.incoming.start,
                p.incoming.duration,
            )
            .is_ok()
            && app.project().timeline.validate().is_ok()
    }
    pub(in crate::automation) fn insert(
        &self,
        project: &mut Project,
    ) -> ct_model::EditResult<ClipId> {
        // The caller has just rechecked current Root/path without yielding and
        // ScopedEditor supplies its CURRENT focused Project to this transaction.
        // Never run Root admission on this projected timeline as if it were Root.
        let incoming_end = end(
            self.placement.incoming.start,
            self.placement.incoming.duration,
        )?;
        let current_end = scope_end(&project.timeline)?;
        if self.path.is_empty() || current_end != self.scope_end || incoming_end > current_end {
            return Err(EditError::InvalidTime);
        }
        // Reuse the identical checked destination/source/private-copy/allocator
        // insertion path; it publishes only the new clip and no old-content edits.
        self.placement.insert(project)
    }
}

#[cfg(test)]
#[path = "focused/tests.rs"]
mod tests;
