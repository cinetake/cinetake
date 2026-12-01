//! One qualified local Group entry via existing GroupTabs, never a path setter.
use super::*;
use ct_model::{Clip, ClipId, ClipSource, Timeline, timeline::MAX_GROUP_DEPTH};

fn invalid(message: &str) -> Failure {
    Failure::new(Code::InvalidEdit, message)
}

fn unique(timeline: &Timeline, id: ClipId) -> Result<(bool, &Clip), Failure> {
    let mut matches = timeline.tracks.iter().flat_map(|track| {
        track
            .clips
            .iter()
            .filter(move |clip| clip.id == id)
            .map(move |clip| (track.locked, clip))
    });
    let found = matches.next().ok_or_else(|| {
        Failure::new(
            Code::NotFound,
            "group clip is absent from the current timeline",
        )
    })?;
    if matches.next().is_some() {
        return Err(invalid("group clip identity is ambiguous"));
    }
    Ok(found)
}

fn destination<'a>(
    root: &'a Timeline,
    path: &[ClipId],
    id: ClipId,
) -> Result<&'a Timeline, Failure> {
    if path.len() >= MAX_GROUP_DEPTH {
        return Err(invalid("group navigation reaches the nesting bound"));
    }
    let mut timeline = root;
    for ancestor in path {
        let (locked, clip) = unique(timeline, *ancestor)
            .map_err(|_| invalid("current composition path is invalid or ambiguous"))?;
        if locked {
            return Err(Failure::new(
                Code::Locked,
                "an enclosing group track is locked",
            ));
        }
        let ClipSource::Group(group) = &clip.source else {
            return Err(invalid("current composition path is not a group path"));
        };
        timeline = &group.timeline;
    }
    let (locked, clip) = unique(timeline, id)?;
    if locked {
        return Err(Failure::new(Code::Locked, "the group track is locked"));
    }
    let ClipSource::Group(group) = &clip.source else {
        return Err(invalid("the current clip is not a Group"));
    };
    if matches!(
        timeline_end::inspect(&group.timeline),
        TimelineEndInfo::Invalid {}
    ) {
        return Err(invalid(
            "the destination composition end is not representable",
        ));
    }
    Ok(&group.timeline)
}

impl Session {
    pub(super) fn focus_group(
        &mut self,
        app: &mut EditorApp,
        ctx: &Context,
        document: Option<&DocumentRef>,
        clip: U64,
    ) -> Result<Outcome, Failure> {
        self.fresh(app, document)?;
        automation_mutation_ready(app)?;
        if self.files.busy() || self.inputs.busy() || ctx.egui_wants_keyboard_input() {
            return Err(Failure::new(
                Code::Busy,
                "finish the active operation first",
            ));
        }
        let path = app.doc.editor.path();
        destination(&app.root_project().timeline, path, ClipId(clip.0))?;
        let mut expected = path.to_vec();
        expected.push(ClipId(clip.0));
        // The single UI call owns pause, LocalView restoration and source hooks.
        // Admission refuses active typing; no forced live-edit finish is added.
        crate::ui::groups::open(app, ClipId(clip.0));
        self.approved(app)?;
        if app.doc.editor.path() != expected {
            return Err(invalid(
                "ordinary Group navigation did not reach the expected scope",
            ));
        }
        ctx.request_repaint();
        Ok(Outcome::GroupFocused {
            document: self.document_ref(app),
            clip,
        })
    }
}

#[cfg(test)]
#[path = "focus_group/tests.rs"]
mod tests;
