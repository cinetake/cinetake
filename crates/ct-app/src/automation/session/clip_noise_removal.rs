//! O(1) saved amount only, with no source, validity, acquisition or DSP work.
use super::{ClipNoiseRemoval, ClipPoseValue};
use ct_model::Clip;

pub(super) fn inspect(clip: &Clip) -> ClipNoiseRemoval {
    clip.audio
        .effects
        .noise_removal
        .as_ref()
        .map_or(ClipNoiseRemoval::None {}, |saved| {
            ClipPoseValue::from_saved(saved.amount).map_or(ClipNoiseRemoval::Invalid {}, |amount| {
                ClipNoiseRemoval::Finite { amount }
            })
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        EditorApp,
        automation::{protocol::*, session::Session},
        document::Document,
    };
    use ct_model::{ClipSource, Project, Time, audio::NoiseRemoval};
    use egui::Context;
    use serde_json::json;

    #[test]
    fn noise_removal_raw_read_distinguishes_none_zero_legacy_and_invalid_with_inert_retry() {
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
        assert_eq!(inspect(&clip), ClipNoiseRemoval::None {});
        for amount in [-0.0_f32, 0.0, 2.0, -1.0] {
            clip.audio.effects.noise_removal = Some(NoiseRemoval { amount });
            let bits = amount.to_bits();
            let finite = inspect(&clip);
            assert_ne!(finite, ClipNoiseRemoval::None {});
            assert_eq!(
                serde_json::to_value(finite).unwrap(),
                json!({"state":"finite","amount":amount.to_string()})
            );
            assert_eq!(
                clip.audio.effects.noise_removal.unwrap().amount.to_bits(),
                bits
            );
        }
        for amount in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            clip.audio.effects.noise_removal = Some(NoiseRemoval { amount });
            assert_eq!(inspect(&clip), ClipNoiseRemoval::Invalid {});
        }
        clip.audio.effects.noise_removal = None;
        let mut project = Project::default();
        let id = project.timeline.insert_clip(0, clip).unwrap();
        let ctx = Context::default();
        let mut app =
            EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
        app.doc = Document::new(project, None);
        // Deliberate raw legacy observation on a non-audio source, not setter permission.
        app.doc.editor.apply_untracked(|p| {
            p.timeline.tracks[0].clips[0].audio.effects.noise_removal =
                Some(NoiseRemoval { amount: 2.0 })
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
        let mut session = Session::new(&app, "noise-removal-raw-read".into()).unwrap();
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
            serde_json::to_value(page.clips[0].audio_noise_removal.as_ref().unwrap()).unwrap(),
            json!({"state":"finite","amount":"2"})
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
