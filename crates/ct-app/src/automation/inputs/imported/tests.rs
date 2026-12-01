//! Pure post-adoption snapshot mechanics, not a native import/approval fixture.
use super::*;
use crate::{document::Document, settings::Settings};
use ct_model::{Clip, ClipSource, Group, MediaInfo, Project, Time, Timeline};
use egui::Context;

fn fixture() -> (EditorApp, MediaItem) {
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let item = MediaItem {
        id: MediaId(7),
        path: "declared-ledger-only.media".into(),
        name: "Original".into(),
        cursor: None,
        info: MediaInfo {
            duration: Time::from_millis(2000),
            container: "declared".into(),
            video: vec![],
            audio: vec![],
            file_size: 9,
            is_still_image: false,
        },
        provenance: None,
    };
    let mut project = Project::default();
    project.media.push(item.clone());
    app.doc = Document::new(project, None);
    (app, item)
}
#[test]
fn successful_import_snapshot_is_not_saved_metadata_and_keeps_bounded_strong_source_authority() {
    let (mut app, item) = fixture();
    let mut inputs = Inputs::default();
    assert!(
        inputs.current_import(&app, item.id).is_none(),
        "saved metadata alone is never an import receipt"
    );
    // Unit-test the private snapshot created ONLY after successful adoption in
    // production. No native/grant success is asserted by this trusted fixture.
    inputs.imported.push(Imported::capture(&app, item.clone()));
    assert!(inputs.current_import(&app, item.id).is_some());
    app.doc
        .editor
        .apply_untracked(|project| project.media[0].name = "Renamed".into());
    assert!(
        inputs.current_import(&app, item.id).is_some(),
        "name/revision alone do not change source approval"
    );
    for reason in 0..4 {
        let (mut app, item) = fixture();
        let mut records = Inputs::default();
        records.imported.push(Imported::capture(&app, item.clone()));
        app.doc.editor.apply_untracked(|project| match reason {
            0 => project.media.push(project.media[0].clone()),
            1 => project.media[0].path = "other-declared.media".into(),
            2 => project.media[0].info.file_size += 1,
            _ => project.media[0].cursor = Some("declared-input-log".into()),
        });
        assert!(
            records.current_import(&app, item.id).is_none(),
            "reason{reason}"
        );
    }
    let mut group = None;
    app.doc.editor.apply_untracked(|project| {
        project.timeline = Timeline::with_tracks(1);
        let mut child = Timeline::with_tracks(1);
        child
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_millis(1000),
                    ClipSource::Color([1, 2, 3, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        group = Some(
            project
                .timeline
                .insert_clip(
                    0,
                    Clip::new(
                        Time::ZERO,
                        Time::from_millis(1000),
                        ClipSource::Group(Box::new(Group::new(child))),
                        Time::ZERO,
                        Some(Time::from_millis(1000)),
                    ),
                )
                .unwrap(),
        );
    });
    assert!(app.doc.editor.focus(vec![group.unwrap()]));
    assert!(
        inputs.current_import(&app, item.id).is_some(),
        "focused view changes alone do not change source approval"
    );
    app.doc
        .editor
        .apply_edit("A real history step", |project| {
            project.settings.background[0] = 17;
            Ok::<_, ct_model::EditError>(())
        })
        .unwrap();
    assert!(inputs.current_import(&app, item.id).is_some());
    assert!(app.doc.editor.undo());
    assert!(
        inputs.current_import(&app, item.id).is_none(),
        "Undo advances source-identity epoch"
    );
    assert!(app.doc.editor.redo());
    assert!(
        inputs.current_import(&app, item.id).is_none(),
        "Redo cannot resurrect the old epoch"
    );
    let (mut app, item) = fixture();
    let mut inputs = Inputs::default();
    inputs.imported.push(Imported::capture(&app, item.clone()));
    let replacement = app.doc.editor.clone();
    app.doc.editor = replacement;
    assert!(
        inputs.current_import(&app, item.id).is_none(),
        "equal numeric state in another editor owner is not approval"
    );
    let (app, item) = fixture();
    let mut inputs = Inputs {
        imported: (0..MAX_SUCCESSFUL_IMPORTS)
            .map(|_| Imported::capture(&app, item.clone()))
            .collect(),
        ..Inputs::default()
    };
    assert!(inputs.import_capacity(0));
    assert!(!inputs.import_capacity(1));
    assert!(!inputs.import_capacity(usize::MAX));
    inputs.revoke();
    assert!(inputs.current_import(&app, item.id).is_none());
    assert!(inputs.import_capacity(MAX_SUCCESSFUL_IMPORTS));
}
