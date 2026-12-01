//! O(1) saved whole-slot read, with no source lookup, validation or DSP work.
use super::{ClipAudioLimiter, ClipPoseValue};
use ct_model::Clip;

pub(super) fn inspect(clip: &Clip) -> ClipAudioLimiter {
    let Some(saved) = clip.audio.effects.limiter.as_ref() else {
        return ClipAudioLimiter::None {};
    };
    match (
        ClipPoseValue::from_saved(saved.ceiling_db),
        ClipPoseValue::from_saved(saved.release_ms),
    ) {
        (Some(ceiling_db), Some(release_ms)) => ClipAudioLimiter::Finite {
            ceiling_db,
            release_ms,
        },
        _ => ClipAudioLimiter::Invalid {},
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
    use ct_model::{ClipSource, Project, Time, audio::Limiter};
    use egui::Context;
    use serde_json::json;

    #[test]
    fn limiter_raw_read_is_source_independent_finite_or_invalid_and_session_retry_is_inert() {
        if crate::isolated_ui_test::run() {
            return;
        }
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_millis(1000),
            ClipSource::Color([1, 2, 3, 255]),
            Time::ZERO,
            None,
        );
        assert_eq!(inspect(&clip), ClipAudioLimiter::None {});
        clip.audio.effects.limiter = Some(Limiter {
            ceiling_db: -0.0,
            release_ms: -1.0,
        });
        assert_eq!(
            serde_json::to_value(inspect(&clip)).unwrap(),
            json!({"state":"finite","ceiling_db":"-0","release_ms":"-1"})
        );
        for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            clip.audio.effects.limiter = Some(Limiter {
                ceiling_db: invalid,
                release_ms: 1.0,
            });
            let before = clip.audio.effects.limiter.unwrap().ceiling_db.to_bits();
            assert_eq!(inspect(&clip), ClipAudioLimiter::Invalid {});
            assert_eq!(
                clip.audio.effects.limiter.unwrap().ceiling_db.to_bits(),
                before
            );
            clip.audio.effects.limiter = Some(Limiter {
                ceiling_db: 0.0,
                release_ms: invalid,
            });
            assert_eq!(inspect(&clip), ClipAudioLimiter::Invalid {});
        }
        // Deliberate raw saved state outside the setter's domain, on a Color clip.
        clip.audio.effects.limiter = None;
        let mut project = Project::default();
        let id = project.timeline.insert_clip(0, clip).unwrap();
        let ctx = Context::default();
        let mut app =
            EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
        app.doc = Document::new(project, None);
        app.doc.editor.apply_untracked(|project| {
            project.timeline.tracks[0].clips[0].audio.effects.limiter = Some(Limiter {
                ceiling_db: -30.0,
                release_ms: 2000.0,
            });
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
        let mut session = Session::new(&app, "limiter-raw-read".into()).unwrap();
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
        assert_eq!(
            serde_json::to_value(page.clips[0].audio_limiter.as_ref().unwrap()).unwrap(),
            json!({"state":"finite","ceiling_db":"-30","release_ms":"2000"})
        );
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
