//! O(1) independent raw slots; legacy simultaneous settings are never repaired.
use super::{ClipAudioLevels, ClipPoseValue, SavedAudioLevel};
use ct_model::Clip;

fn observe(value: Option<f32>) -> SavedAudioLevel {
    value.map_or(SavedAudioLevel::None {}, |value| {
        ClipPoseValue::from_saved(value).map_or(SavedAudioLevel::Invalid {}, |value| {
            SavedAudioLevel::Finite { value }
        })
    })
}

pub(super) fn inspect(clip: &Clip) -> ClipAudioLevels {
    ClipAudioLevels {
        leveling: observe(
            clip.audio
                .effects
                .leveling
                .as_ref()
                .map(|saved| saved.target_lufs),
        ),
        normalize: observe(
            clip.audio
                .effects
                .normalize
                .as_ref()
                .map(|saved| saved.peak_db),
        ),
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
        audio::{Leveling, Normalize},
    };
    use egui::Context;
    use serde_json::json;

    #[test]
    fn levels_raw_read_keeps_both_legacy_slots_independent_and_session_retry_inert() {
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
        assert_eq!(
            serde_json::to_value(inspect(&clip)).unwrap(),
            json!({"leveling":{"state":"none"},"normalize":{"state":"none"}})
        );
        clip.audio.effects.leveling = Some(Leveling {
            target_lufs: f32::NAN,
        });
        clip.audio.effects.normalize = Some(Normalize { peak_db: -0.0 });
        assert_eq!(
            serde_json::to_value(inspect(&clip)).unwrap(),
            json!({"leveling":{"state":"invalid"},"normalize":{"state":"finite","value":"-0"}})
        );
        clip.audio.effects.leveling = Some(Leveling {
            target_lufs: -100.0,
        });
        clip.audio.effects.normalize = Some(Normalize {
            peak_db: f32::INFINITY,
        });
        assert_eq!(
            serde_json::to_value(inspect(&clip)).unwrap(),
            json!({"leveling":{"state":"finite","value":"-100"},"normalize":{"state":"invalid"}})
        );
        clip.audio.effects.leveling = None;
        clip.audio.effects.normalize = None;
        let mut project = Project::default();
        let id = project.timeline.insert_clip(0, clip).unwrap();
        let ctx = Context::default();
        let mut app =
            EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
        app.doc = Document::new(project, None);
        // Raw observation setup, intentionally retaining both legacy fields.
        app.doc.editor.apply_untracked(|p| {
            let effects = &mut p.timeline.tracks[0].clips[0].audio.effects;
            effects.leveling = Some(Leveling {
                target_lufs: -100.0,
            });
            effects.normalize = Some(Normalize { peak_db: -0.0 });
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
        let mut session = Session::new(&app, "levels-raw-read-token".into()).unwrap();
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
            serde_json::to_value(page.clips[0].audio_levels.as_ref().unwrap()).unwrap(),
            json!({"leveling":{"state":"finite","value":"-100"},"normalize":{"state":"finite","value":"-0"}})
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
        assert_eq!(
            app.root_project().timeline.tracks[0].clips[0]
                .audio
                .effects
                .normalize
                .unwrap()
                .peak_db
                .to_bits(),
            (-0.0_f32).to_bits()
        );
    }
}
