mod extra;
mod paint;

use ct_app::{
    EditorApp,
    settings::Settings,
    ui::{markers, timeline},
};
use ct_i18n::Language;
use ct_model::{Clip, ClipId, ClipMarker, ClipSource, MarkerAddress, MarkerId, Project, Time};
use egui::{Context, RawInput, Rect, pos2, vec2};

const VISIBLE: &str = "Visible clip marker Omega";
const ROOT_VISIBLE: &str = "Visible timeline marker";
const ROOT_BEFORE: &str = "Timeline sentinel before";
const SMALL_COUNT: usize = 32;
const HIDDEN_COUNT: usize = 128;
const HIDDEN_BYTES: usize = 16 * 1024;
const VISIBLE_ID: MarkerId = MarkerId(1);

#[derive(Debug, Clone, Copy)]
pub enum Surface {
    List,
    Flags,
}

pub struct Fixture {
    ctx: Context,
    app: EditorApp,
    clip: ClipId,
    before: Project,
    before_undo: Project,
    selected: MarkerAddress,
    document: u64,
    revision: u64,
    undo: Option<u64>,
    redo: Option<u64>,
    epoch: u64,
    dirty: bool,
    marker_window_open: bool,
}

impl Fixture {
    pub fn new(surface: Surface) -> Self {
        let ctx = Context::default();
        let settings = Settings {
            language: Some(Language::English),
            ..Settings::default()
        };
        let mut app = EditorApp::new_without_playback(&ctx, settings, None, None);
        // Consume the initial empty-timeline fit before installing long content.
        // Otherwise that pending request overrides the explicit viewport below.
        ctx.run_ui(input(), |ui| timeline::show(ui, &mut app))
            .drop_without_applying_deltas();
        let (clip, root_marker) = app
            .edit("Generated marker payload fixture", |project| {
                let mut clip = Clip::new(
                    Time::ZERO,
                    Time::from_seconds(900.0),
                    ClipSource::Color([35, 85, 140, 255]),
                    Time::ZERO,
                    None,
                );
                clip.name = Some("Marker payload owner".into());
                clip.markers.push(ClipMarker {
                    id: VISIBLE_ID,
                    source_time: Time::from_seconds(1.0),
                    label: VISIBLE.into(),
                });
                // Short rows fill the visible list before the large later payload.
                for index in 0..SMALL_COUNT {
                    clip.markers.push(ClipMarker {
                        id: MarkerId(index as u64 + 2),
                        source_time: Time::from_seconds(2.0 + index as f64),
                        label: format!("Small spacer marker {index}"),
                    });
                }
                let body = "x".repeat(HIDDEN_BYTES);
                for index in 0..HIDDEN_COUNT {
                    clip.markers.push(ClipMarker {
                        id: MarkerId(index as u64 + SMALL_COUNT as u64 + 2),
                        source_time: Time::from_seconds(600.0 + index as f64 * 2.0),
                        label: format!("Hidden marker {index}\n{body}"),
                    });
                }
                let id = project.timeline.insert_clip(0, clip)?;
                let root = project
                    .timeline
                    .add_marker(Time::from_millis(500), ROOT_BEFORE);
                Ok((id, root))
            })
            .unwrap();
        let before_undo = app.root_project().clone();
        app.edit("Marker history sentinel", |project| {
            project.timeline.rename_marker(root_marker, ROOT_VISIBLE)
        })
        .unwrap();
        app.project().timeline.validate().unwrap();
        assert_eq!(
            app.project().timeline.clip(clip).unwrap().markers.len(),
            HIDDEN_COUNT + SMALL_COUNT + 1
        );
        assert_eq!(
            app.project().timeline.resolved_markers().len(),
            HIDDEN_COUNT + SMALL_COUNT + 2
        );
        markers::open_clip(&mut app, clip, VISIBLE_ID);
        app.state.markers.open = matches!(surface, Surface::List);
        app.state.selection.clear();
        app.settings.show_properties = false;
        app.settings.show_tools = false;
        app.state.timeline.pixels_per_second = 120.0;
        app.state.timeline.scroll_seconds = 0.0;
        app.state.timeline.range = Some((Time::from_millis(25), Time::from_millis(975)));
        app.state.playhead = Time::from_millis(50);
        let selected = app.state.markers.selected.clone().unwrap();
        let before = app.root_project().clone();
        let document = app.doc.instance_id();
        let revision = app.doc.editor.revision();
        let undo = app.doc.editor.undo_id();
        assert!(undo.is_some());
        let redo = app.doc.editor.redo_id();
        let epoch = app.doc.editor.identity_epoch();
        let dirty = app.doc.is_dirty();
        let marker_window_open = app.state.markers.open;
        Self {
            ctx,
            app,
            clip,
            before,
            before_undo,
            selected,
            document,
            revision,
            undo,
            redo,
            epoch,
            dirty,
            marker_window_open,
        }
    }

    pub fn hidden_text_bytes(&self) -> usize {
        self.app
            .project()
            .timeline
            .clip(self.clip)
            .unwrap()
            .markers
            .iter()
            .filter(|marker| marker.source_time >= Time::from_seconds(600.0))
            .map(|marker| marker.label.len())
            .sum()
    }

    pub fn assert_preserved(&self) {
        assert!(
            self.app.root_project() == &self.before,
            "paint changed marker/project data"
        );
        assert_eq!(
            self.app.state.markers.selected.as_ref(),
            Some(&self.selected)
        );
        assert_eq!(self.app.state.markers.open, self.marker_window_open);
        assert!(self.app.state.markers.drag.is_none());
        assert!(self.app.state.selection.is_empty());
        assert_eq!(self.app.state.playhead, Time::from_millis(50));
        assert_eq!(
            self.app.state.timeline.range,
            Some((Time::from_millis(25), Time::from_millis(975)))
        );
        assert_eq!(self.app.state.timeline.pixels_per_second, 120.0);
        assert_eq!(self.app.state.timeline.scroll_seconds, 0.0);
        assert_eq!(self.app.state.timeline.scroll_y, 0.0);
        assert_eq!(self.app.doc.instance_id(), self.document);
        assert_eq!(self.app.doc.editor.revision(), self.revision);
        assert_eq!(self.app.doc.editor.undo_id(), self.undo);
        assert_eq!(self.app.doc.editor.redo_id(), self.redo);
        assert_eq!(self.app.doc.editor.identity_epoch(), self.epoch);
        assert_eq!(self.app.doc.is_dirty(), self.dirty);
        assert!(self.app.doc.editor.path().is_empty());
        assert_eq!(self.app.settings.effective_language(), Language::English);
    }

    pub fn assert_undo_redo_preserved(&mut self) {
        assert!(self.app.doc.editor.undo());
        assert!(
            self.app.root_project() == &self.before_undo,
            "preexisting marker rename must remain the next Undo"
        );
        assert!(self.app.doc.editor.redo());
        assert!(self.app.root_project() == &self.before);
        assert_eq!(self.app.doc.editor.undo_id(), self.undo);
    }
}

fn input() -> RawInput {
    RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 700.0))),
        ..Default::default()
    }
}

mod properties_open;
