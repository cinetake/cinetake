use ct_app::{EditorApp, document::Document, settings::Settings, ui::properties};
use ct_i18n::Language;
use ct_model::{Clip, ClipId, ClipMarker, ClipSource, Group, MarkerId, Project, Time, Timeline};
use egui::{Context, RawInput, Rect, pos2, vec2};

mod paint;
const OWNER: &str = "Generated inspector wrapper";
const CHILD_PREFIX: &str = "Unseen child marker";
const COUNT: usize = 64;
const LENGTH: Time = Time::from_millis(900_000);

#[derive(Clone, Copy)]
enum Kind {
    Group,
    Color,
    StillGroup,
}

pub struct Fixture {
    ctx: Context,
    app: EditorApp,
    owner: ClipId,
    before: Project,
    undo_project: Project,
    document: u64,
    revision: u64,
    epoch: u64,
    undo: Option<u64>,
    dirty: bool,
}

impl Fixture {
    pub fn new(large: bool) -> Self {
        Self::build(large, Kind::Group)
    }
    pub fn color(large: bool) -> Self {
        Self::build(large, Kind::Color)
    }
    pub fn still_group(large: bool) -> Self {
        Self::build(large, Kind::StillGroup)
    }

    fn build(large: bool, kind: Kind) -> Self {
        let ctx = Context::default();
        let mut app = EditorApp::new_without_playback(
            &ctx,
            Settings {
                language: Some(Language::English),
                ..Default::default()
            },
            None,
            None,
        );
        let mut project = Project::default();
        project.timeline = Timeline::with_tracks(1);
        let mut clip = Clip::new(
            Time::ZERO,
            LENGTH,
            ClipSource::Color([35, 85, 140, 255]),
            Time::ZERO,
            None,
        );
        // Keep the own-marker viewport's presented first rows small. The 64
        // large labels are strictly later; accessibility for visible rows is real.
        let offset = if matches!(kind, Kind::Color) { 32 } else { 0 };
        for index in 0..offset {
            clip.markers.push(ClipMarker {
                id: MarkerId(index as u64 + 1),
                source_time: Time::from_millis(index as i64 * 1000),
                label: format!("Visible small marker {index:03}"),
            });
        }
        let payload = "x".repeat(if large { 32 * 1024 } else { 8 });
        for index in 0..COUNT {
            clip.markers.push(ClipMarker {
                id: MarkerId((offset + index) as u64 + 1),
                source_time: Time::from_millis(600_000 + index as i64 * 2_000),
                label: format!("{CHILD_PREFIX} {index:03}\n{payload}"),
            });
        }
        let mut wrapper = match kind {
            Kind::Color => clip,
            Kind::Group | Kind::StillGroup => {
                let mut child = Timeline::with_tracks(1);
                child.insert_clip(0, clip).unwrap();
                let mut wrapper = Clip::new(
                    Time::ZERO,
                    LENGTH,
                    ClipSource::Group(Box::new(Group::new(child))),
                    Time::ZERO,
                    Some(LENGTH),
                );
                if matches!(kind, Kind::StillGroup) {
                    wrapper.speed = ct_model::Speed::STILL;
                    wrapper.source_in = Time::from_millis(1000);
                    assert!(wrapper.is_still() && !wrapper.can_change_speed());
                } else {
                    assert!(wrapper.can_change_speed());
                }
                wrapper
            }
        };
        wrapper.name = Some(OWNER.to_owned());
        let owner = project.timeline.insert_clip(0, wrapper).unwrap();
        let sentinel = project
            .timeline
            .add_marker(Time::from_millis(500), "History before");
        project.timeline.validate().unwrap();
        app.doc = Document::new(project, None);
        let undo_project = app.root_project().clone();
        app.edit("Properties history sentinel", |project| {
            project.timeline.rename_marker(sentinel, "History after")
        })
        .unwrap();
        app.state.selection = vec![owner];
        app.settings.show_properties = true;
        app.settings.show_tools = false;
        app.state.playhead = Time::from_millis(50);
        app.state.timeline.range = Some((Time::from_millis(25), Time::from_millis(975)));
        assert!(!app.state.markers.open && app.state.markers.selected.is_none());
        let before = app.root_project().clone();
        let document = app.doc.instance_id();
        let revision = app.doc.editor.revision();
        let epoch = app.doc.editor.identity_epoch();
        let undo = app.doc.editor.undo_id();
        assert!(undo.is_some() && app.doc.editor.redo_id().is_none());
        let dirty = app.doc.is_dirty();
        Self {
            ctx,
            app,
            owner,
            before,
            undo_project,
            document,
            revision,
            epoch,
            undo,
            dirty,
        }
    }

    pub fn hidden_text_bytes(&self) -> usize {
        let owner = self.app.project().timeline.clip(self.owner).unwrap();
        let markers = match &owner.source {
            ClipSource::Group(group) => {
                assert!(
                    owner.markers.is_empty(),
                    "wrapper marker body has no payload"
                );
                let clips = &group.timeline.tracks[0].clips;
                assert_eq!(clips.len(), 1);
                &clips[0].markers
            }
            ClipSource::Color(_) => &owner.markers,
            _ => panic!("only actual Color or Group sources belong to this fixture"),
        };
        assert_eq!(
            markers.len(),
            COUNT
                + if matches!(owner.source, ClipSource::Color(_)) {
                    32
                } else {
                    0
                }
        );
        markers.iter().map(|marker| marker.label.len()).sum()
    }

    pub fn assert_preserved(&self) {
        assert!(
            self.app.root_project() == &self.before,
            "Properties paint changed model data"
        );
        assert_eq!(self.app.state.selection, vec![self.owner]);
        assert_eq!(self.app.state.playhead, Time::from_millis(50));
        assert_eq!(
            self.app.state.timeline.range,
            Some((Time::from_millis(25), Time::from_millis(975)))
        );
        assert!(!self.app.state.markers.open && self.app.state.markers.selected.is_none());
        assert_eq!(self.app.doc.instance_id(), self.document);
        assert_eq!(self.app.doc.editor.revision(), self.revision);
        assert_eq!(self.app.doc.editor.identity_epoch(), self.epoch);
        assert_eq!(self.app.doc.editor.undo_id(), self.undo);
        assert!(self.app.doc.editor.redo_id().is_none());
        assert_eq!(self.app.doc.is_dirty(), self.dirty);
        assert!(self.app.doc.editor.path().is_empty());
        assert_eq!(self.app.settings.effective_language(), Language::English);
    }

    pub fn assert_undo_redo_preserved(&mut self) {
        assert!(self.app.doc.editor.undo());
        assert!(
            self.app.root_project() == &self.undo_project,
            "preexisting history sentinel remains the next Undo"
        );
        assert!(self.app.doc.editor.redo());
        assert!(self.app.root_project() == &self.before);
        assert_eq!(self.app.doc.editor.undo_id(), self.undo);
    }
}
