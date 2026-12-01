//! Runtime identity and local clock of a take survive navigation and asynchronous probing.
use crate::{app::EditorApp, recording_layout::narration_track};
use ct_model::{ClipId, ClipSource, MediaItem, Project, Time, Timeline};

pub(super) struct Owner {
    document: u64,
    epoch: u64,
    path: Vec<ClipId>,
    start: Time,
}

impl Owner {
    pub fn capture(app: &EditorApp, start: Time) -> Self {
        Self {
            document: app.doc.instance_id(),
            epoch: app.doc.editor.identity_epoch(),
            path: app.doc.editor.path().to_vec(),
            start,
        }
    }

    fn timeline<'a>(&self, project: &'a Project) -> Option<&'a Timeline> {
        let mut timeline = &project.timeline;
        for id in &self.path {
            let at = timeline.find(*id)?;
            let track = &timeline.tracks[at.track];
            if track.locked {
                return None;
            }
            let ClipSource::Group(group) = &track.clips[at.index].source else {
                return None;
            };
            timeline = &group.timeline;
        }
        Some(timeline)
    }

    pub fn place(self, app: &mut EditorApp, item: MediaItem) -> Option<MediaItem> {
        let valid =
            self.document == app.doc.instance_id() && self.epoch == app.doc.editor.identity_epoch();
        let target = valid.then(|| self.timeline(app.root_project())).flatten();
        let Some(target) = target else {
            return retain(app, item);
        };
        let was_empty = target.end() == Time::ZERO;
        let focused = app.doc.editor.path() == self.path;
        let clip = EditorApp::clip_for_media(&item, self.start);
        let end = clip.end();
        let placed = app.edit_root("Add narration", |project| {
            if project.media(item.id).is_none() {
                project.media.push(item.clone());
            }
            let timeline = project
                .timeline
                .at_path_mut(&self.path)
                .ok_or(ct_model::EditError::NotFound)?;
            let track = narration_track(&timeline.tracks, self.start, end).unwrap_or_else(|| {
                let top = timeline.tracks.len();
                timeline.add_track(top);
                top
            });
            let id = timeline.insert_clip(track, clip)?;
            project.timeline.refresh_group_lengths();
            Ok(id)
        });
        let Some(id) = placed else {
            return retain(app, item);
        };
        if focused {
            app.set_selection(vec![id]);
            if was_empty {
                app.state.timeline.request_fit();
            }
        }
        None
    }
}

fn retain(app: &mut EditorApp, item: MediaItem) -> Option<MediaItem> {
    // Returning it uses the ordinary root-media adoption path. No clip is inserted
    // into a replacement/current timeline, and the original file is never deleted.
    app.notify(
        ct_i18n::tr!(
            "narration-not-placed",
            path = item.path.display().to_string()
        ),
        true,
    );
    Some(item)
}
