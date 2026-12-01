//! Caption import and the properties panel on generated model data; no media,
//! decoding or devices (only temporary subtitle files).

use super::*;
use crate::document::Document;
use ct_model::{Clip, ClipId, ClipSource, Group, Project, Timeline};
use egui::accesskit::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

#[test]
fn import_replaces_cues_but_keeps_the_lane_camera_follow_setting() {
    let ctx = egui::Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    let mut project = Project::default();
    project
        .timeline
        .captions
        .add(Time::ZERO, ms(500), "Old".into());
    project.timeline.captions.camera_follow = true;
    app.doc = Document::new(project.clone(), None);
    import_text(
        &mut app,
        "1\n00:00:01,000 --> 00:00:02,000\nImported\n",
        CaptionFormat::Srt,
    )
    .unwrap();
    let lane = &app.project().timeline.captions;
    assert!(
        lane.camera_follow,
        "import must not switch to fixed captions"
    );
    assert_eq!(
        lane.cues
            .iter()
            .map(|cue| (cue.start, cue.end, cue.text.as_str()))
            .collect::<Vec<_>>(),
        [(ms(1000), ms(2000), "Imported")]
    );
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &project);
    assert!(!app.doc.editor.can_undo(), "import is one history step");
}

const THREE_CUES: &str = "1\n00:00:00,200 --> 00:00:00,800\nOne\n\n2\n00:00:01,200 --> 00:00:01,800\nTwo\n\n3\n00:00:02,200 --> 00:00:02,800\nThree\n";

/// Three imported cues over three clips; grouping the middle clip moves cue 2.
fn grouped_middle_cue() -> (Project, ClipId) {
    let mut project = Project::default();
    let clips: Vec<_> = [0, 1000, 2000]
        .into_iter()
        .map(|start| {
            project
                .timeline
                .insert_clip(
                    0,
                    Clip::new(
                        ms(start),
                        ms(1000),
                        ClipSource::Color([20, 40, 60, 255]),
                        Time::ZERO,
                        None,
                    ),
                )
                .unwrap()
        })
        .collect();
    project.timeline.captions =
        ct_model::captions::CaptionTrack::parse(THREE_CUES, CaptionFormat::Srt).unwrap();
    let group = project.timeline.group_clips(&[clips[1]]).unwrap();
    assert_eq!(project.timeline.captions.cues.len(), 2);
    (project, group)
}

/// Every cue the outputs show (preview, burn-in, soft subtitles), at root time.
fn output_cues(project: &Project) -> Vec<(Time, Time, String)> {
    let mut cues: Vec<_> = ct_engine::captions::plain_cues(project, (Time::ZERO, Time(i64::MAX)))
        .into_iter()
        .map(|cue| (cue.start, cue.end, cue.text))
        .collect();
    cues.sort();
    cues
}

fn group_lane(app: &EditorApp, group: ClipId) -> usize {
    match &app.root_project().timeline.clip(group).unwrap().source {
        ClipSource::Group(group) => group.timeline.captions.cues.len(),
        _ => unreachable!(),
    }
}

#[test]
fn reimporting_the_exported_file_keeps_each_grouped_cue_once_also_from_an_open_group() {
    let directory = tempfile::tempdir().unwrap();
    let ctx = egui::Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    let (project, group) = grouped_middle_cue();
    app.doc = Document::new(project.clone(), None);
    let path = directory.path().join("captions.srt");
    crate::caption_notices::export_file(&mut app, CaptionFormat::Srt, &path);
    let file = std::fs::read_to_string(&path).unwrap();
    let expected = [
        (200, 800, "One"),
        (1200, 1800, "Two"),
        (2200, 2800, "Three"),
    ]
    .map(|(start, end, text)| (ms(start), ms(end), text.to_owned()));
    assert_eq!(output_cues(&project), expected);
    for open in [false, true] {
        if open {
            crate::ui::groups::open(&mut app, group);
        }
        import_text(&mut app, &file, CaptionFormat::Srt).unwrap();
        let root = app.root_project();
        assert_eq!(output_cues(root), expected, "group open: {open}");
        assert_eq!(
            ct_engine::captions::file_track(root)
                .cues
                .iter()
                .map(|cue| (cue.start, cue.end, cue.text.clone()))
                .collect::<Vec<_>>(),
            expected,
            "group open: {open}"
        );
        assert_eq!(root.timeline.captions.cues.len(), 3);
        assert_eq!(
            group_lane(&app, group),
            0,
            "the file replaced the grouped cue"
        );
        let path_after: &[ClipId] = if open { &[group] } else { &[] };
        assert_eq!(
            app.doc.editor.path(),
            path_after,
            "import keeps the open tab"
        );
        assert_eq!(
            app.state.timeline.captions.selected,
            (!open).then(|| root.timeline.captions.cues[0].id),
            "an open group does not show the imported root cues"
        );
        crate::caption_notices::export_file(&mut app, CaptionFormat::Srt, &path);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), file);
        assert_eq!(app.doc.editor.undo_label(), Some("Import captions"));
        assert!(app.doc.editor.undo());
        assert_eq!(app.root_project(), &project, "group open: {open}");
        assert!(!app.doc.editor.can_undo(), "import is one history step");
    }
}

#[test]
fn import_refuses_to_replace_grouped_cues_on_a_locked_track() {
    let ctx = egui::Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    let (mut project, group) = grouped_middle_cue();
    let track = project.timeline.find(group).unwrap().track;
    project.timeline.tracks[track].locked = true;
    app.doc = Document::new(project.clone(), None);
    let root_cue = project.timeline.captions.cues[0].id;
    select(&mut app, Some(root_cue));
    import_text(&mut app, THREE_CUES, CaptionFormat::Srt).unwrap();
    assert_eq!(app.root_project(), &project);
    assert!(!app.doc.editor.can_undo());
    assert_eq!(app.state.timeline.captions.selected, Some(root_cue));
    let notice = app.state.notice.as_ref().unwrap();
    assert!(notice.is_error);
    assert_eq!(notice.text, tr("edit-error-locked"));
}

#[test]
fn import_from_an_open_group_on_a_locked_track_is_refused_like_its_palette_entry() {
    let ctx = egui::Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    let mut project = Project::default();
    let clip = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(1000),
                ClipSource::Color([20, 40, 60, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    // The group holds no cue, so the import would leave the locked group unchanged.
    let group = project.timeline.group_clips(&[clip]).unwrap();
    project
        .timeline
        .captions
        .add(ms(1500), ms(1900), "Root".into());
    let track = project.timeline.find(group).unwrap().track;
    project.timeline.tracks[track].locked = true;
    app.doc = Document::new(project.clone(), None);
    crate::ui::groups::open(&mut app, group);
    assert!(app.is_focused_scope_locked());
    let palette = crate::palette_commands::ContextCommand::ImportCaptions;
    assert!(!palette.enabled(&app));
    import_text(&mut app, THREE_CUES, CaptionFormat::Srt).unwrap();
    assert_eq!(
        app.root_project(),
        &project,
        "the panel agrees with the palette"
    );
    assert!(!app.doc.editor.can_undo());
    assert_eq!(app.doc.editor.path(), &[group][..]);
    let notice = app.state.notice.as_ref().unwrap();
    assert!(notice.is_error);
    assert_eq!(notice.text, tr("edit-error-locked"));
}

#[test]
fn caption_properties_are_disabled_in_a_group_on_a_locked_track() {
    let mut child = Timeline::with_tracks(1);
    let cue = child.captions.add(ms(100), ms(900), "Local".into());
    child
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(1000),
                ClipSource::Color([20, 40, 60, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let mut project = Project::default();
    let group = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(1000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(ms(1000)),
            ),
        )
        .unwrap();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(480.0, 900.0))
        .build_ui_state(
            move |ui, state: &mut Option<EditorApp>| {
                let app = state.get_or_insert_with(|| {
                    let mut app = EditorApp::new_without_playback(
                        ui.ctx(),
                        crate::app::tests::settings(),
                        None,
                        None,
                    );
                    app.doc = Document::new(project.clone(), None);
                    crate::ui::groups::open(&mut app, group);
                    select(&mut app, Some(cue));
                    app
                });
                let palette = crate::theme::Palette::of(ui);
                show(ui, app, &palette);
            },
            None,
        );
    harness.run_steps(3);
    let label = tr("cap-text");
    assert!(
        !harness
            .get_by_role_and_label(Role::MultilineTextInput, &label)
            .accesskit_node()
            .is_disabled(),
        "an unlocked group keeps its cue editable"
    );
    harness
        .state_mut()
        .as_mut()
        .unwrap()
        .doc
        .editor
        .apply_root_untracked(|p| p.timeline.tracks[0].locked = true);
    harness.run_steps(3);
    let app = harness.state().as_ref().unwrap();
    assert!(app.is_focused_scope_locked());
    assert_eq!(app.doc.editor.path().to_vec(), vec![group]);
    let before = app.root_project().clone();
    assert!(
        harness
            .get_by_role_and_label(Role::MultilineTextInput, &label)
            .accesskit_node()
            .is_disabled(),
        "typing would be reverted every frame, so the field must be read-only"
    );
    harness
        .get_by_role_and_label(Role::MultilineTextInput, &label)
        .click();
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::MultilineTextInput, &label)
        .type_text(" typed");
    harness.run_steps(3);
    let app = harness.state().as_ref().unwrap();
    assert_eq!(app.root_project(), &before);
    assert!(!app.doc.editor.can_undo());
}
