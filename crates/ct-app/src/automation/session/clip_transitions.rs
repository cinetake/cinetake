//! Exact raw edge metadata only; duration/source/candidate admission is separate.
use super::ClipTransitions;
use ct_model::Clip;

pub(super) fn inspect(clip: &Clip) -> ClipTransitions {
    ClipTransitions {
        start: clip.transitions.start.map(Into::into),
        end: clip.transitions.end.map(Into::into),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        EditorApp,
        automation::{protocol::*, session::Session},
        document::Document,
    };
    use ct_model::{
        ClipSource, Project, Time,
        animation::Easing,
        transition::{Direction, Transition, TransitionKind},
    };
    use egui::Context;
    #[test]
    fn transition_raw_read_preserves_both_legacy_clocks_kind_easing_and_session_history() {
        if crate::isolated_ui_test::run() {
            return;
        }
        let clip = Clip::new(
            Time::ZERO,
            Time::from_millis(1000),
            ClipSource::Color([1, 2, 3, 255]),
            Time::ZERO,
            None,
        );
        assert_eq!(
            inspect(&clip),
            ClipTransitions {
                start: None,
                end: None
            }
        );
        let mut project = Project::default();
        let id = project.timeline.insert_clip(0, clip).unwrap();
        let ctx = Context::default();
        let mut app =
            EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
        app.doc = Document::new(project, None);
        let start = Transition {
            kind: TransitionKind::Fade,
            duration: Time(-7),
            easing: None,
        };
        let end = Transition {
            kind: TransitionKind::Cube(Direction::Down),
            duration: Time(i64::MAX),
            easing: Some(Easing::Hold),
        };
        // Raw observation setup, deliberately outside the write/adoption domain.
        app.doc.editor.apply_untracked(|p| {
            let edge = &mut p.timeline.tracks[0].clips[0].transitions;
            edge.start = Some(start);
            edge.end = Some(end);
        });
        app.state.selection = vec![id];
        app.state.playhead = Time(7);
        app.state.timeline.range = Some((Time(1), Time(8)));
        let before = app.root_project().clone();
        let history = (
            app.doc.editor.revision(),
            app.doc.editor.undo_id(),
            app.doc.editor.redo_id(),
            app.doc.is_dirty(),
        );
        let view = (
            app.state.selection.clone(),
            app.state.playhead,
            app.state.timeline.range,
        );
        let mut session = Session::new(&app, "transition-raw-read-owned-token".into()).unwrap();
        let request = Request {
            version: API_VERSION,
            sequence: U64(1),
            document: None,
            command: Command::Inspect {
                clip_offset: U64(0),
                marker_offset: U64(0),
                limit: 1,
            },
        };
        let reply = session.dispatch(&mut app, &ctx, request.clone());
        let Outcome::Inspection(page) = reply.result.as_ref().unwrap() else {
            panic!("ordinary inspection required")
        };
        assert_eq!(page.clips.len(), 1);
        let raw = page.clips[0].transitions.unwrap();
        assert_eq!(raw.start.unwrap().to_model(), start);
        assert_eq!(raw.end.unwrap().to_model(), end);
        assert_eq!(session.dispatch(&mut app, &ctx, request), reply);
        assert_eq!(app.root_project(), &before);
        assert_eq!(
            (
                app.doc.editor.revision(),
                app.doc.editor.undo_id(),
                app.doc.editor.redo_id(),
                app.doc.is_dirty()
            ),
            history
        );
        assert_eq!(
            (
                app.state.selection.clone(),
                app.state.playhead,
                app.state.timeline.range
            ),
            view
        );
    }
}
