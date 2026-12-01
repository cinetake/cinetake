//! Constant-size raw whole-slot projection; no DSP/source or parameter checks.
use super::{ClipAudioCompressor, ClipPoseValue};
use ct_model::Clip;

pub(super) fn inspect(clip: &Clip) -> ClipAudioCompressor {
    let Some(saved) = clip.audio.effects.compressor.as_ref() else {
        return ClipAudioCompressor::None {};
    };
    match (
        ClipPoseValue::from_saved(saved.threshold_db),
        ClipPoseValue::from_saved(saved.ratio),
        ClipPoseValue::from_saved(saved.attack_ms),
        ClipPoseValue::from_saved(saved.release_ms),
        ClipPoseValue::from_saved(saved.makeup_db),
        ClipPoseValue::from_saved(saved.knee_db),
    ) {
        (
            Some(threshold_db),
            Some(ratio),
            Some(attack_ms),
            Some(release_ms),
            Some(makeup_db),
            Some(knee_db),
        ) => ClipAudioCompressor::Finite {
            threshold_db,
            ratio,
            attack_ms,
            release_ms,
            makeup_db,
            knee_db,
        },
        _ => ClipAudioCompressor::Invalid {},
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
    use ct_model::{ClipSource, Project, Time, audio::Compressor};
    use egui::Context;
    use serde_json::json;

    #[test]
    fn compressor_raw_read_preserves_legacy_scalars_and_session_history_without_source_work() {
        if crate::isolated_ui_test::run() {
            return;
        }
        let raw = Compressor {
            threshold_db: -0.0,
            ratio: -1.0,
            attack_ms: 0.0,
            release_ms: 5000.0,
            makeup_db: -1.0,
            knee_db: 100.0,
        };
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_millis(1000),
            ClipSource::Color([1, 2, 3, 255]),
            Time::ZERO,
            None,
        );
        assert_eq!(inspect(&clip), ClipAudioCompressor::None {});
        clip.audio.effects.compressor = Some(raw);
        let expected = json!({"state":"finite","threshold_db":"-0","ratio":"-1","attack_ms":"0","release_ms":"5000","makeup_db":"-1","knee_db":"100"});
        assert_eq!(serde_json::to_value(inspect(&clip)).unwrap(), expected);
        for invalid in [
            Compressor {
                threshold_db: f32::NAN,
                ..raw
            },
            Compressor {
                ratio: f32::INFINITY,
                ..raw
            },
            Compressor {
                attack_ms: f32::NEG_INFINITY,
                ..raw
            },
            Compressor {
                release_ms: f32::NAN,
                ..raw
            },
            Compressor {
                makeup_db: f32::INFINITY,
                ..raw
            },
            Compressor {
                knee_db: f32::NEG_INFINITY,
                ..raw
            },
        ] {
            clip.audio.effects.compressor = Some(invalid);
            assert_eq!(inspect(&clip), ClipAudioCompressor::Invalid {});
        }
        clip.audio.effects.compressor = None;
        let mut project = Project::default();
        let id = project.timeline.insert_clip(0, clip).unwrap();
        let ctx = Context::default();
        let mut app =
            EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
        app.doc = Document::new(project, None);
        // Raw saved metadata observation, deliberately outside the setter's domain.
        app.doc.editor.apply_untracked(|p| {
            p.timeline.tracks[0].clips[0].audio.effects.compressor = Some(raw)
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
        let mut session = Session::new(&app, "compressor-raw-read".into()).unwrap();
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
            serde_json::to_value(page.clips[0].audio_compressor.as_ref().unwrap()).unwrap(),
            expected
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
                .compressor
                .unwrap()
                .threshold_db
                .to_bits(),
            (-0.0_f32).to_bits()
        );
    }
}
