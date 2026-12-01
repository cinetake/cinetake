use super::*;
use crate::screenshot_tutorial::{Click, Job, Preview, Stamp, Step, source};
use crate::{document::Document, scoped_editor::EditorOwner};
use ct_model::Project;
use std::{
    path::PathBuf,
    sync::{Arc, atomic::AtomicBool},
};

#[derive(Debug, PartialEq)]
struct EditorSnapshot {
    project: Project,
    owner: EditorOwner,
    document: u64,
    epoch: u64,
    revision: u64,
    path: Option<PathBuf>,
    scope: Vec<ct_model::ClipId>,
    selection: Vec<ct_model::ClipId>,
    history: (Option<u64>, Option<u64>),
    dirty: bool,
    live: bool,
    playhead: Time,
    range: Option<(Time, Time)>,
    settings: crate::settings::Settings,
}
fn editor(app: &EditorApp) -> EditorSnapshot {
    EditorSnapshot {
        project: app.root_project().clone(),
        owner: app.doc.editor.owner(),
        document: app.doc.instance_id(),
        epoch: app.doc.editor.identity_epoch(),
        revision: app.doc.editor.revision(),
        path: app.doc.path.clone(),
        scope: app.doc.editor.path().to_vec(),
        selection: app.state.selection.clone(),
        history: (app.doc.editor.undo_id(), app.doc.editor.redo_id()),
        dirty: app.doc.is_dirty(),
        live: app.has_open_live_edit(),
        playhead: app.state.playhead,
        range: app.state.timeline.range,
        settings: app.settings.clone(),
    }
}
fn refused(review: &mut Review, app: &EditorApp, selected: usize) {
    let steps = review.steps.clone();
    let current = review.selected;
    let time = review.preview_time;
    let preview = review
        .preview
        .as_ref()
        .map(|preview| preview as *const Preview);
    let error = review.error.clone();
    let before = editor(app);
    assert!(!review.duplicate_selected(app, selected));
    assert_eq!(review.steps.len(), steps.len());
    assert!(review.steps.iter().zip(&steps).all(|(a, b)| a.same_as(b)));
    assert_eq!(review.selected, current);
    assert_eq!(review.preview_time, time);
    assert_eq!(
        review
            .preview
            .as_ref()
            .map(|preview| preview as *const Preview),
        preview
    );
    assert_eq!(review.error, error);
    assert_eq!(editor(app), before);
}

#[test]
fn duplicate_shares_source_preserves_authored_fields_and_refuses_cap_busy_stale_and_bad_clocks() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("generated.png");
    image::RgbaImage::from_pixel(32, 16, image::Rgba([230, 60, 40, 255]))
        .save(&path)
        .unwrap();
    let original_bytes = std::fs::read(&path).unwrap();
    let source = source::load(path.clone(), &AtomicBool::new(false)).unwrap();
    let original = Step {
        source,
        duration: Time::from_millis(1234) + Time(7),
        label: "  Original λ label  ".into(),
        focus: Some([0.1, 0.2, 0.7, 0.6]),
        click: Some(Click {
            point: [0.25, 0.75],
            at: Time::from_millis(400) + Time(3),
        }),
        dissolve: Time::from_millis(333) + Time(5),
    };
    let ctx = egui::Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    app.doc = Document::new(Project::default(), None);
    let mut review = Review {
        open: true,
        stamp: Some(Stamp::capture(&app)),
        steps: vec![
            original.clone(),
            Step {
                label: "Neighbor".into(),
                ..original.clone()
            },
        ],
        preview_time: Time(11),
        ..Default::default()
    };
    review.preview = Some(Preview::new(&review.steps, &app, review.start).unwrap());
    let before = editor(&app);
    assert!(review.can_duplicate(&app));
    assert!(review.duplicate_selected(&app, 0));
    assert_eq!(review.steps.len(), 3);
    assert_eq!(review.selected, 1);
    assert_eq!(review.preview_time, original.duration);
    assert!(
        review.preview.is_none(),
        "the owned preview was invalidated"
    );
    assert!(review.steps[0].same_as(&original));
    assert!(review.steps[1].same_as(&original));
    assert!(Arc::ptr_eq(
        &review.steps[0].source,
        &review.steps[1].source
    ));
    assert_eq!(review.steps[2].label, "Neighbor");
    review.steps[1].label.push_str(" copy");
    review.steps[1].duration = Time::from_millis(1800);
    review.steps[1].focus = None;
    review.steps[1].click = None;
    review.steps[1].dissolve = Time::ZERO;
    assert!(
        review.steps[0].same_as(&original),
        "draft values are independent"
    );
    assert_eq!(editor(&app), before);

    let steps = review.steps.clone();
    review.steps = vec![original.clone(); MAX_STEPS];
    review.preview = Some(Preview::new(&review.steps, &app, review.start).unwrap());
    assert!(!review.can_duplicate(&app));
    refused(&mut review, &app, 1);
    review.steps = steps;
    review.preview = Some(Preview::new(&review.steps, &app, review.start).unwrap());
    let (release, held) = std::sync::mpsc::channel();
    review.job = Some(Job {
        cancel: Arc::new(AtomicBool::new(false)),
        worker: Some(std::thread::spawn(move || {
            held.recv().unwrap();
            Ok(Vec::new())
        })),
    });
    assert!(!review.can_duplicate(&app));
    refused(&mut review, &app, 1);
    release.send(()).unwrap();
    drop(review.job.take());
    assert!(review.can_duplicate(&app));
    refused(&mut review, &app, 0); // queued for a different selected row
    review.selected = usize::MAX;
    assert!(!review.can_duplicate(&app));
    refused(&mut review, &app, usize::MAX);
    review.selected = 1;
    review.steps[0].duration = Time(i64::MAX);
    assert!(!review.can_duplicate(&app));
    refused(&mut review, &app, 1);
    review.steps[0].duration = original.duration;
    app.edit_project_live("Existing unchanged typing", |_| Ok(()));
    assert!(!review.can_duplicate(&app));
    refused(&mut review, &app, 1);
    assert!(app.has_open_live_edit());
    app.finish_live_edit();
    app.doc.editor = app.doc.editor.clone();
    assert!(
        !review.can_duplicate(&app),
        "equal contents do not replace strong ownership"
    );
    refused(&mut review, &app, 1);
    assert_eq!(std::fs::read(path).unwrap(), original_bytes);
}
