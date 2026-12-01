use super::*;
use egui::epaint::Shape;
use std::fmt::Write;

pub(super) const COUNT: usize = 256;
pub(super) const TARGET: usize = 180;

pub(super) fn start(index: usize) -> Time {
    Time::from_seconds(index as f64 * 2.0)
}

pub(super) struct Fixture {
    pub(super) ids: Vec<CaptionId>,
    source: String,
}

impl Fixture {
    pub(super) fn install(h: &mut Harness<'static, Option<EditorApp>>) -> Self {
        let mut source =
            "\u{feff}WEBVTT\r\n\r\nNOTE generated caption UI fixture\r\n\r\n".to_owned();
        for index in 0..COUNT {
            let seconds = index * 2;
            let title = if index == TARGET {
                format!(
                    "Caption row {index:03} · Привет · Grüße · 日本語 — complete untruncated label"
                )
            } else {
                format!("Caption row {index:03}")
            };
            write!(
                source,
                "cue-{index}-Ж\r\n00:{:02}:{:02}.000 --> 00:{:02}:{:02}.000 align:start\r\n\
                 {title}\r\nSecond line stays stored.\r\n\r\n",
                seconds / 60,
                seconds % 60,
                (seconds + 1) / 60,
                (seconds + 1) % 60,
            )
            .unwrap();
        }
        ct_app::ui::captions::import_text(app(h), &source, CaptionFormat::WebVtt).unwrap();
        app(h)
            .edit("Generated asymmetric caption fades", |p| {
                for cue in &mut p.timeline.captions.cues {
                    cue.fade = CaptionFade::with_durations(
                        cue.end - cue.start,
                        Time::from_millis(200),
                        Time::from_millis(300),
                    );
                }
                Ok(())
            })
            .unwrap();
        let ids = app(h)
            .project()
            .timeline
            .captions
            .cues
            .iter()
            .map(|cue| cue.id)
            .collect();
        app(h).state.active_tool = Tool::Captions;
        app(h).settings.show_tools = true;
        app(h).state.playhead = Time::ZERO;
        h.run_idle();
        focus_lane(h, 0);
        Self { ids, source }
    }

    pub(super) fn cue(&self, h: &mut Harness<'static, Option<EditorApp>>, index: usize) -> Caption {
        app(h)
            .project()
            .timeline
            .captions
            .cue(self.ids[index])
            .unwrap()
            .clone()
    }

    pub(super) fn row_label(
        &self,
        h: &mut Harness<'static, Option<EditorApp>>,
        index: usize,
    ) -> String {
        let cue = self.cue(h, index);
        format!(
            "{} · {}",
            cue.start.timecode(app(h).frame_rate()),
            cue.text.lines().next().unwrap()
        )
    }

    pub(super) fn lane_label(
        &self,
        h: &mut Harness<'static, Option<EditorApp>>,
        index: usize,
    ) -> String {
        format!("{}: {}", tr("cap-cue"), self.cue(h, index).text)
    }

    pub(super) fn assert_import(&self, h: &mut Harness<'static, Option<EditorApp>>) {
        assert!(
            app(h)
                .project()
                .timeline
                .captions
                .export(CaptionFormat::WebVtt)
                == self.source,
            "view-only interaction must preserve BOM/CRLF/identifiers/settings and all text"
        );
    }
}

pub(super) fn focus_lane(h: &mut Harness<'static, Option<EditorApp>>, index: usize) {
    app(h).state.timeline.pixels_per_second = 120.0;
    app(h).state.timeline.scroll_seconds = (index as f32 * 2.0 - 1.0).max(0.0);
    h.run_idle();
}

fn is_row(label: &str) -> bool {
    label.contains(" · Caption row ")
}

pub(super) fn row_count(h: &Harness<'static, Option<EditorApp>>) -> usize {
    h.query_all_by_role(Role::Button)
        .filter(|node| {
            node.accesskit_node()
                .label()
                .is_some_and(|label| is_row(&label))
        })
        .count()
}

pub(super) fn painted_row(h: &Harness<'static, Option<EditorApp>>, label: &str) -> Option<Rect> {
    let rect = h.query_by_role_and_label(Role::Button, label)?.rect();
    let painted = h.output().shapes.iter().any(|clipped| {
        clipped.clip_rect.contains_rect(rect.shrink(0.5)) && text_shape(&clipped.shape, label)
    });
    painted.then_some(rect)
}

fn text_shape(shape: &Shape, label: &str) -> bool {
    match shape {
        Shape::Text(text) => text.galley.job.text == label,
        Shape::Vec(shapes) => shapes.iter().any(|shape| text_shape(shape, label)),
        _ => false,
    }
}

pub(super) fn any_painted_row(h: &Harness<'static, Option<EditorApp>>) -> bool {
    h.query_all_by_role(Role::Button).any(|node| {
        node.accesskit_node()
            .label()
            .is_some_and(|label| is_row(&label) && painted_row(h, &label).is_some())
    })
}

pub(super) struct Snapshot {
    project: Project,
    revision: u64,
    undo: Option<u64>,
    redo: Option<u64>,
    dirty: bool,
}

impl Snapshot {
    pub(super) fn take(h: &mut Harness<'static, Option<EditorApp>>) -> Self {
        Self {
            project: app(h).root_project().clone(),
            revision: app(h).doc.editor.revision(),
            undo: app(h).doc.editor.undo_id(),
            redo: app(h).doc.editor.redo_id(),
            dirty: app(h).doc.is_dirty(),
        }
    }

    pub(super) fn assert_same(&self, h: &mut Harness<'static, Option<EditorApp>>) {
        assert!(app(h).root_project() == &self.project);
        assert_eq!(app(h).doc.editor.revision(), self.revision);
        assert_eq!(app(h).doc.editor.undo_id(), self.undo);
        assert_eq!(app(h).doc.editor.redo_id(), self.redo);
        assert_eq!(app(h).doc.is_dirty(), self.dirty);
    }
}
