mod paint;

use ct_app::{EditorApp, settings::Settings, ui::captions};
use ct_i18n::Language;
use ct_model::{
    Project, Time,
    captions::{CaptionFade, CaptionFormat, CaptionId},
};
use egui::Context;
use std::fmt::Write;

const VISIBLE: &str = "Visible imported caption Ω";
const HIDDEN_CUES: usize = 1024;
const HIDDEN_TEXT_BYTES: usize = 16 * 1024;

#[derive(Clone, Copy, Debug)]
pub enum Surface {
    Drawer,
    Lane,
}

pub struct Fixture {
    ctx: Context,
    app: EditorApp,
    imported: String,
    before: Project,
    selected: CaptionId,
    revision: u64,
    undo: Option<u64>,
    redo: Option<u64>,
    epoch: u64,
    dirty: bool,
}

impl Fixture {
    pub fn new() -> Self {
        let ctx = Context::default();
        let settings = Settings {
            language: Some(Language::English),
            ..Settings::default()
        };
        let mut app = EditorApp::new_without_playback(&ctx, settings, None, None);
        let imported = document();
        captions::import_text(&mut app, &imported, CaptionFormat::WebVtt).unwrap();
        let selected = app.state.timeline.captions.selected.unwrap();
        assert_eq!(app.project().timeline.captions.cues.len(), HIDDEN_CUES + 1);
        assert_eq!(
            app.project().timeline.captions.cue(selected).unwrap().text,
            VISIBLE
        );
        app.edit("Fixture asymmetric fades", |project| {
            for cue in &mut project.timeline.captions.cues {
                cue.fade = CaptionFade::with_durations(
                    cue.end - cue.start,
                    Time::from_millis(100),
                    Time::from_millis(300),
                );
                assert!(cue.fade.is_some());
            }
            Ok(())
        })
        .unwrap();
        app.project().timeline.captions.validate().unwrap();
        app.state.timeline.pixels_per_second = 120.0;
        app.state.timeline.scroll_seconds = 0.0;
        app.state.timeline.range = Some((Time::from_millis(25), Time::from_millis(975)));
        app.state.playhead = Time::from_millis(50);
        let before = app.root_project().clone();
        let revision = app.doc.editor.revision();
        let undo = app.doc.editor.undo_id();
        assert!(undo.is_some());
        let redo = app.doc.editor.redo_id();
        let epoch = app.doc.editor.identity_epoch();
        let dirty = app.doc.is_dirty();
        Self {
            ctx,
            app,
            imported,
            before,
            selected,
            revision,
            undo,
            redo,
            epoch,
            dirty,
        }
    }

    pub fn hidden_text_bytes(&self) -> usize {
        self.app
            .project()
            .timeline
            .captions
            .cues
            .iter()
            .skip(1)
            .map(|cue| cue.text.len())
            .sum()
    }

    pub fn assert_preserved(&self) {
        // Boolean equality intentionally avoids dumping the multi-megabyte fixture.
        assert!(
            self.app.root_project() == &self.before,
            "painting changed caption/project data"
        );
        assert!(
            self.app
                .project()
                .timeline
                .captions
                .export(CaptionFormat::WebVtt)
                == self.imported,
            "painting changed the exact BOM/CRLF/identifier/settings round trip"
        );
        assert_eq!(
            self.app.state.timeline.captions.selected,
            Some(self.selected)
        );
        assert_eq!(self.app.state.playhead, Time::from_millis(50));
        assert_eq!(
            self.app.state.timeline.range,
            Some((Time::from_millis(25), Time::from_millis(975)))
        );
        assert!(self.app.state.timeline.captions.drag.is_none());
        assert_eq!(self.app.doc.editor.revision(), self.revision);
        assert_eq!(self.app.doc.editor.undo_id(), self.undo);
        assert_eq!(self.app.doc.editor.redo_id(), self.redo);
        assert_eq!(self.app.doc.editor.identity_epoch(), self.epoch);
        assert_eq!(self.app.doc.is_dirty(), self.dirty);
        for index in [0, HIDDEN_CUES] {
            let fade = self.app.project().timeline.captions.cues[index]
                .fade
                .as_ref()
                .unwrap();
            assert_eq!(fade.opacity_at(Time::from_millis(50)), 0.5);
            assert_eq!(fade.opacity_at(Time::from_millis(850)), 0.5);
        }
    }

    pub fn assert_undo_redo_preserved(&mut self) {
        assert!(self.app.doc.editor.undo());
        assert!(
            self.app
                .project()
                .timeline
                .captions
                .cues
                .iter()
                .all(|cue| cue.fade.is_none()),
            "the preexisting single fade command must still be the next undo"
        );
        assert!(
            self.app
                .project()
                .timeline
                .captions
                .export(CaptionFormat::WebVtt)
                == self.imported
        );
        assert!(self.app.doc.editor.redo());
        assert!(self.app.root_project() == &self.before);
        assert_eq!(self.app.doc.editor.undo_id(), self.undo);
    }
}

fn document() -> String {
    let mut text = format!(
        "\u{feff}WEBVTT\r\n\r\nNOTE generated fixture; no user subtitles\r\n\r\n\
         visible-id\r\n00:00:00.000 --> 00:00:01.000 align:start\r\n{VISIBLE}\r\n\r\n"
    );
    let body = "x".repeat(HIDDEN_TEXT_BYTES);
    // First lines are deliberately short: saved later lines are the hidden cost,
    // not an intentionally expensive visible text-layout workload.
    for index in 0..HIDDEN_CUES {
        let start = 600 + index * 2;
        let end = start + 1;
        write!(
            text,
            "hidden-{index}-Ж\r\n{:02}:{:02}:{:02}.000 --> {:02}:{:02}:{:02}.000 \
             position:25% align:start\r\nHidden {index}\r\n{body}\r\n\r\n",
            start / 3600,
            start / 60 % 60,
            start % 60,
            end / 3600,
            end / 60 % 60,
            end % 60,
        )
        .unwrap();
    }
    text
}
