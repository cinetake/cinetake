//! Actual full-shell missing Generate control witness with owned generated PCM.
//! No recognition, playback device, capture device, model or download is needed.
use super::*;
use ct_model::{Clip, ClipId, ClipSource, MediaId, MediaItem, Project, Time};
use std::io::Write;

struct Fixture {
    directory: Option<tempfile::TempDir>,
    path: std::path::PathBuf,
    bytes: Vec<u8>,
}
impl Fixture {
    fn new() -> Self {
        let directory = tempfile::Builder::new()
            .prefix("cinetake-p4-generate-control-")
            .tempdir()
            .unwrap();
        let path = directory.path().join("generated-mono.wav");
        const RATE: u32 = 16_000;
        let data_len = 2 * RATE * 2;
        let mut bytes = Vec::with_capacity(44 + data_len as usize);
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16_u32.to_le_bytes());
        bytes.extend_from_slice(&1_u16.to_le_bytes());
        bytes.extend_from_slice(&1_u16.to_le_bytes());
        bytes.extend_from_slice(&RATE.to_le_bytes());
        bytes.extend_from_slice(&(RATE * 2).to_le_bytes());
        bytes.extend_from_slice(&2_u16.to_le_bytes());
        bytes.extend_from_slice(&16_u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_len.to_le_bytes());
        for frame in 0..2 * RATE {
            let sample: i16 = if frame % 80 < 40 { 4096 } else { -4096 };
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        std::fs::write(&path, &bytes).unwrap();
        Self {
            directory: Some(directory),
            path,
            bytes,
        }
    }

    fn project(&self) -> (Project, ClipId) {
        let mut project = Project::default();
        let info = ct_media::probe(&self.path).unwrap();
        assert!(info.video.is_empty());
        assert_eq!(info.audio.len(), 1);
        assert_eq!(info.audio[0].index, 0);
        assert_eq!(info.audio[0].channels, 1);
        assert_eq!(info.duration, Time::from_millis(2000));
        let duration = info.duration;
        project.media.push(MediaItem {
            id: MediaId(1),
            name: "Generated caption source".into(),
            path: self.path.clone(),
            info,
            cursor: None,
            provenance: None,
        });
        let id = project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    duration,
                    ClipSource::Media {
                        media: MediaId(1),
                        video_stream: None,
                        audio_stream: Some(0),
                    },
                    Time::ZERO,
                    Some(duration),
                ),
            )
            .unwrap();
        project.timeline.validate().unwrap();
        project.validate_media_references().unwrap();
        (project, id)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        if std::thread::panicking()
            && let Some(directory) = self.directory.take()
        {
            let path = directory.keep();
            let _ = writeln!(
                std::io::stderr(),
                "RETAINED_P4_GENERATE_CONTROL_INPUT={}",
                path.display()
            );
        }
    }
}

fn history(a: &EditorApp) -> (Option<u64>, Option<u64>, u64, bool, String) {
    (
        a.doc.editor.undo_id(),
        a.doc.editor.redo_id(),
        a.doc.editor.revision(),
        a.doc.is_dirty(),
        a.root_project().to_json(None).unwrap(),
    )
}

pub fn flow(require_generate: bool) {
    let fixture = Fixture::new();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    let (project, id) = fixture.project();
    {
        let a = app(&mut h);
        a.doc = ct_app::document::Document::new(project, None);
        a.media.reset_for(a.doc.root_project());
        a.state.selection = vec![id];
        let cue = a
            .edit("Existing manual caption", |project| {
                Ok(project.timeline.captions.add(
                    Time::ZERO,
                    Time::from_millis(1000),
                    "Existing manual caption".into(),
                ))
            })
            .unwrap();
        ct_app::ui::captions::select(a, Some(cue));
        a.state.active_tool = ct_app::ui::tools::Tool::Captions;
        a.settings.show_tools = true;
    }
    run_until(&mut h, |a| {
        a.media.get(MediaId(1)).is_some_and(|entry| {
            entry.status == ct_app::media_library::EntryStatus::Ready && entry.waveform.is_some()
        })
    });
    h.run_idle();
    let before = history(app(&mut h));
    assert!(
        before.0.is_some(),
        "fixture must preserve a nonempty real editor history"
    );
    assert_eq!(app(&mut h).state.selection, vec![id]);
    assert!(!app(&mut h).player.is_playing());
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Add caption");
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Import captions…");
    h.get_by_label("Caption text");
    assert_eq!(history(app(&mut h)), before);
    assert_eq!(std::fs::read(&fixture.path).unwrap(), fixture.bytes);
    if require_generate {
        assert!(
            h.query_by_role_and_label(egui::accesskit::Role::Button, "Generate captions")
                .is_some(),
            "P4_MISSING_GENERATE_CONTROL: selected ready mono source in the actual Captions drawer must expose Generate captions"
        );
    }
    h.run_idle();
    assert_eq!(
        history(app(&mut h)),
        before,
        "merely presenting the controls must not edit manual cues or history"
    );
    assert_eq!(std::fs::read(&fixture.path).unwrap(), fixture.bytes);
    assert!(!app(&mut h).player.is_playing());
}
