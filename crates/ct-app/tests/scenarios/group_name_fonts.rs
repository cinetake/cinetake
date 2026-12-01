//! Next-slice candidates: generated model, real visible names, no media or devices.
use super::*;
use ct_model::{Clip, ClipId, ClipSource, Group, Project, Time, Timeline};
use egui::{Context, FontId, Rect, accesskit::Role, epaint::Shape};

#[path = "group_name_fonts/surfaces.rs"]
mod surfaces;

type H = Harness<'static, Option<EditorApp>>;
const ASCII: &str = "Generated ASCII name";
const CJK: &str = "日本語";

pub fn editor() {
    surfaces::editor();
}
pub fn tab() {
    surfaces::tab();
}
pub fn timeline() {
    surfaces::timeline();
}

fn missing(ctx: &Context) -> Vec<char> {
    ctx.fonts_mut(|fonts| {
        CJK.chars()
            .filter(|ch| !fonts.has_glyph(&FontId::proportional(14.0), *ch))
            .collect()
    })
}

fn host_fonts() {
    let ctx = Context::default();
    let mut fonts = ct_app::fonts::FontState::install(&ctx, Language::English);
    fonts.ensure_cjk(&ctx, Language::English);
    ctx.run_ui(Default::default(), |_| {})
        .drop_without_applying_deltas();
    assert!(
        missing(&ctx).is_empty(),
        "HOST FONT PREREQUISITE, not a product RED"
    );
}

fn glyphs(h: &H, surface: &str) {
    assert_eq!(ct_i18n::language(), Language::English);
    assert!(
        missing(&h.ctx).is_empty(),
        "{surface} must request installed CJK glyphs in a fresh English UI"
    );
}

fn fresh(group: bool) -> (H, ClipId) {
    host_fonts();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1440.0, 1200.0));
    h.run_idle();
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(1);
    let duration = Time::from_millis(6000);
    let source = if group {
        let mut child = Timeline::with_tracks(1);
        child
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    duration,
                    ClipSource::Color([30, 80, 130, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        ClipSource::Group(Box::new(Group::new(child)))
    } else {
        ClipSource::Color([30, 80, 130, 255])
    };
    let mut clip = Clip::new(
        Time::from_millis(100_000),
        duration,
        source,
        Time::ZERO,
        group.then_some(duration),
    );
    clip.name = Some(ASCII.into());
    let id = project.timeline.insert_clip(0, clip).unwrap();
    project.timeline.validate().unwrap();
    app(&mut h)
        .edit("Generated name fixture", |p| {
            *p = project;
            Ok(())
        })
        .unwrap();
    app(&mut h).settings.show_tools = false;
    app(&mut h).settings.show_properties = false;
    app(&mut h).state.selection.clear();
    h.run_idle();
    app(&mut h).state.timeline.pixels_per_second = 120.0;
    app(&mut h).state.timeline.scroll_seconds = 0.0;
    h.run_idle();
    assert!(
        !missing(&h.ctx).is_empty(),
        "fresh tested Context is not preloaded by the separate host control"
    );
    (h, id)
}

fn set_name(h: &mut H, id: ClipId, name: &str) {
    app(h)
        .edit("Generated name change", |p| {
            let at = p.timeline.find(id).unwrap();
            p.timeline.tracks[at.track].clips[at.index].name = Some(name.into());
            Ok(())
        })
        .unwrap();
}

fn settle(h: &mut H) {
    h.run_idle();
    h.step();
    h.run_idle();
}

fn painted(h: &H, text: &str, area: Rect) -> bool {
    fn within(shape: &Shape, clip: Rect, text: &str, area: Rect) -> bool {
        match shape {
            Shape::Text(t) => {
                t.galley.job.text == text
                    && clip
                        .intersect(shape.visual_bounding_rect())
                        .intersect(area)
                        .is_positive()
            }
            Shape::Vec(v) => v.iter().any(|s| within(s, clip, text, area)),
            _ => false,
        }
    }
    h.output()
        .shapes
        .iter()
        .any(|s| within(&s.shape, s.clip_rect, text, area))
}

struct Snapshot {
    project: Project,
    document: u64,
    revision: u64,
    epoch: u64,
    undo: Option<u64>,
    redo: Option<u64>,
    dirty: bool,
    path: Vec<ClipId>,
    selection: Vec<ClipId>,
    playhead: Time,
}
impl Snapshot {
    fn take(a: &EditorApp) -> Self {
        Self {
            project: a.root_project().clone(),
            document: a.doc.instance_id(),
            revision: a.doc.editor.revision(),
            epoch: a.doc.editor.identity_epoch(),
            undo: a.doc.editor.undo_id(),
            redo: a.doc.editor.redo_id(),
            dirty: a.doc.is_dirty(),
            path: a.doc.editor.path().to_vec(),
            selection: a.state.selection.clone(),
            playhead: a.state.playhead,
        }
    }
    fn check(&self, a: &EditorApp) {
        assert_eq!(a.root_project(), &self.project);
        assert_eq!(a.doc.instance_id(), self.document);
        assert_eq!(a.doc.editor.revision(), self.revision);
        assert_eq!(a.doc.editor.identity_epoch(), self.epoch);
        assert_eq!(a.doc.editor.undo_id(), self.undo);
        assert_eq!(a.doc.editor.redo_id(), self.redo);
        assert_eq!(a.doc.is_dirty(), self.dirty);
        assert_eq!(a.doc.editor.path(), self.path);
        assert_eq!(a.state.selection, self.selection);
        assert_eq!(a.state.playhead, self.playhead);
    }
}

// No hidden AccessKit node is required: inspect actual clipped text shapes.
fn painted_outside(h: &H, text: &str, allowed: Rect) -> bool {
    fn outside(shape: &Shape, clip: Rect, text: &str, allowed: Rect) -> bool {
        match shape {
            Shape::Text(t) if t.galley.job.text == text => {
                let visible = clip.intersect(shape.visual_bounding_rect());
                visible.is_positive() && !visible.intersects(allowed)
            }
            Shape::Vec(v) => v.iter().any(|s| outside(s, clip, text, allowed)),
            _ => false,
        }
    }
    h.output()
        .shapes
        .iter()
        .any(|s| outside(&s.shape, s.clip_rect, text, allowed))
}

#[path = "group_name_fonts/extras.rs"]
mod extras;

pub fn paste() {
    extras::paste();
}

pub fn disabled() {
    extras::disabled();
}

pub fn heading() {
    extras::heading();
}

pub fn hidden_editor() {
    extras::hidden_editor();
}

pub fn labels() {
    extras::labels();
}

#[path = "group_name_fonts/navigation.rs"]
mod navigation;

pub fn hidden_tab() {
    navigation::hidden_tab();
}

pub fn localized() {
    navigation::localized();
}
