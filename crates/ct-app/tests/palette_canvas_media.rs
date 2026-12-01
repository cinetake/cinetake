//! Independently named canvas/media surfaces and their shared command semantics.
use ct_app::{
    EditorApp,
    palette_commands::{self, Command},
    settings::Settings,
    ui::{
        canvas::{CanvasMode, CanvasZoom},
        tools::Tool,
    },
};
use ct_model::{Clip, ClipId, ClipSource, MediaId, MediaInfo, MediaItem, Time, VideoStreamInfo};

fn editor() -> (egui::Context, EditorApp) {
    let ctx = egui::Context::default();
    let app = EditorApp::new(
        &ctx,
        Settings {
            language: Some(ct_i18n::Language::English),
            ..Settings::default()
        },
        None,
        None,
    );
    (ctx, app)
}

/// Expectations come from the existing visible controls, independently of any
/// future leaf registry. Category prefixes are allowed but names must be exact.
fn named(name: &str) -> Command {
    let suffix = format!(": {name}");
    let commands: Vec<_> = palette_commands::all()
        .into_iter()
        .filter(|command| {
            let label = command.label();
            label == name || label.ends_with(&suffix)
        })
        .collect();
    assert_eq!(
        commands.len(),
        1,
        "one discoverable command for visible operation {name:?}, got {commands:?}"
    );
    commands[0]
}

fn color() -> Clip {
    Clip::new(
        Time::ZERO,
        Time::from_seconds(3.0),
        ClipSource::Color([40, 90, 160, 255]),
        Time::ZERO,
        None,
    )
}

fn media(id: MediaId, name: &str) -> MediaItem {
    MediaItem {
        id,
        path: format!("missing-g4-{name}.png").into(),
        name: name.into(),
        cursor: None,
        info: MediaInfo {
            duration: Time::ZERO,
            container: "png_pipe".into(),
            video: vec![VideoStreamInfo {
                index: 0,
                width: 64,
                height: 48,
                frame_rate: None,
                codec: "png".into(),
                pixel_format: "rgba".into(),
                rotation: 0,
                bit_rate: None,
                title: None,
            }],
            audio: vec![],
            file_size: 0,
            is_still_image: true,
        },
        provenance: None,
    }
}

fn locked_child(app: &mut EditorApp) -> ClipId {
    let group = app
        .edit("Nested fixture", |project| {
            let leaf = project.timeline.insert_clip(0, color())?;
            let group = project.timeline.group_clips(&[leaf])?;
            let at = project.timeline.find(group).unwrap();
            project.timeline.tracks[at.track].locked = true;
            Ok(group)
        })
        .unwrap();
    app.doc.editor.focus(vec![group]);
    assert!(app.is_focused_scope_locked());
    group
}

#[test]
fn canvas_modes_zoom_and_guides_are_searchable_and_dispatch_without_project_edits() {
    let (ctx, mut app) = editor();
    let project = app.root_project().clone();
    let undo = app.doc.editor.undo_id();
    for (name, mode) in [
        ("Pan", CanvasMode::Pan),
        ("Crop", CanvasMode::Crop),
        ("Select", CanvasMode::Select),
    ] {
        let command = named(name);
        assert!(
            command.enabled(&app),
            "workspace mode needs no clip selection"
        );
        command.execute(&mut app, &ctx);
        assert_eq!(app.state.canvas.mode, mode);
    }
    for percent in [25, 50, 75, 100, 150, 200] {
        named(&format!("{percent} %")).execute(&mut app, &ctx);
        assert_eq!(app.state.canvas.zoom, CanvasZoom::Percent(percent));
    }
    app.state.canvas.pan = [80.0, -30.0];
    named("Fit").execute(&mut app, &ctx);
    assert_eq!(app.state.canvas.zoom, CanvasZoom::Fit);
    assert_eq!(app.state.canvas.pan, [0.0; 2]);
    for (name, initial) in [
        ("Safe areas (5% / 10%)", app.state.canvas.safe_areas),
        (
            "Snap to canvas and clips (Alt bypasses)",
            app.state.canvas.snap_guides,
        ),
    ] {
        let command = named(name);
        command.execute(&mut app, &ctx);
        let actual = if name.starts_with("Safe") {
            app.state.canvas.safe_areas
        } else {
            app.state.canvas.snap_guides
        };
        assert_eq!(actual, !initial);
        command.execute(&mut app, &ctx);
    }
    assert_eq!(app.root_project(), &project);
    assert_eq!(app.doc.editor.undo_id(), undo);
}

#[test]
fn clip_zoom_opener_is_independent_of_selection_and_does_not_apply_a_zoom() {
    let (ctx, mut app) = editor();
    app.state.camera.composition = true;
    app.settings.show_tools = false;
    let project = app.root_project().clone();
    let undo = app.doc.editor.undo_id();
    let open = named("Clip zoom");
    assert!(open.enabled(&app));
    open.execute(&mut app, &ctx);
    assert_eq!(app.state.active_tool, Tool::Animations);
    assert!(!app.state.camera.composition);
    assert!(app.settings.show_tools);
    assert_eq!(app.root_project(), &project);
    assert_eq!(app.doc.editor.undo_id(), undo);
}

#[test]
fn crop_reset_command_rechecks_scope_and_uses_one_undo() {
    let (ctx, mut app) = editor();
    let id = app
        .edit("Crop fixture", |project| {
            let mut clip = color();
            clip.transform.crop.value = [0.1, 0.2, 0.1, 0.0];
            project.timeline.insert_clip(0, clip)
        })
        .unwrap();
    app.state.selection = vec![id];
    let before = app.root_project().clone();
    let reset = named("Reset crop");
    assert!(reset.enabled(&app));
    reset.execute(&mut app, &ctx);
    assert_eq!(
        app.project()
            .timeline
            .clip(id)
            .unwrap()
            .transform
            .crop
            .value,
        [0.0; 4]
    );
    app.doc.editor.undo();
    assert_eq!(app.root_project(), &before);
    app.edit("Lock crop", |project| {
        project.timeline.tracks[0].locked = true;
        Ok(())
    })
    .unwrap();
    let locked = app.root_project().clone();
    let undo = app.doc.editor.undo_id();
    assert!(!reset.enabled(&app));
    reset.execute(&mut app, &ctx);
    assert_eq!(app.root_project(), &locked);
    assert_eq!(app.doc.editor.undo_id(), undo);
}

#[test]
fn media_operations_are_named_and_disabled_without_a_target() {
    let (_, app) = editor();
    for name in [
        "Preview",
        "Add to Timeline at Playhead",
        "Remove from Media Bin",
        "Locate file…",
        "Close Preview",
    ] {
        assert!(
            !named(name).enabled(&app),
            "{name} cannot act on an absent target"
        );
    }
    // These names are the existing media-bin dropdown choices, not a copy of a
    // future command enumeration. Search text itself is intentionally not listed.
    for name in [
        "All media",
        "Video",
        "Audio",
        "Images",
        "Used",
        "Unused",
        "Import order",
        "Name",
        "Duration",
        "Media type",
        "Reverse order",
    ] {
        assert!(
            named(name).enabled(&app),
            "presentation command {name} needs no selected item"
        );
    }
}

#[test]
fn relink_is_discoverable_for_a_missing_selected_root_asset_in_a_locked_child() {
    let (_, mut app) = editor();
    let id = app
        .edit("Missing asset", |project| {
            let id = project.new_media_id();
            project.media.push(media(id, "lost-original"));
            Ok(id)
        })
        .unwrap();
    locked_child(&mut app);
    app.state.selected_media = Some(id);
    assert!(
        named("Locate file…").enabled(&app),
        "relink is an explicit root-asset operation"
    );
    // The native picker is deliberately not invoked by this baseline.
}

#[test]
fn unused_root_media_removal_is_one_undo_even_inside_a_locked_child() {
    let (_, mut app) = editor();
    let id = app
        .edit("Unused asset", |project| {
            let id = project.new_media_id();
            project.media.push(media(id, "unused"));
            Ok(id)
        })
        .unwrap();
    let group = locked_child(&mut app);
    app.state.selected_media = Some(id);
    let before = app.root_project().clone();
    let undo = app.doc.editor.undo_id();
    assert!(!app.root_project().is_media_used(id));
    // Existing public helper: this independently exposes the focused/root edit
    // mismatch before any new registry or leaf dispatch implementation exists.
    app.remove_media(id);
    assert!(
        app.root_project().media(id).is_none(),
        "unused assets are global, so a locked child must not prevent removal"
    );
    assert_eq!(app.root_project().timeline, before.timeline);
    assert_eq!(app.doc.editor.path(), &[group]);
    assert_ne!(app.doc.editor.undo_id(), undo);
    assert!(app.state.selected_media.is_none());
    app.doc.editor.undo();
    assert_eq!(
        app.root_project(),
        &before,
        "one undo restores the removed root asset"
    );
    app.doc.editor.redo();
    assert!(app.root_project().media(id).is_none());
}

#[test]
fn stale_media_selection_never_falls_back_to_unrelated_selected_clip() {
    use ct_app::ui::media_bin::commands::Command as Media;
    let (ctx, mut app) = editor();
    let (first, second, clip) = app
        .edit("Assets", |project| {
            let first = project.new_media_id();
            project.media.push(media(first, "first"));
            let second = project.new_media_id();
            project.media.push(media(second, "second"));
            let clip = project.timeline.insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(2.0),
                    ClipSource::Media {
                        media: second,
                        video_stream: Some(0),
                        audio_stream: None,
                    },
                    Time::ZERO,
                    None,
                ),
            )?;
            Ok((first, second, clip))
        })
        .unwrap();
    app.state.selected_media = Some(first);
    app.state.selection = vec![clip];
    assert!(Media::Remove.enabled(&app));
    app.edit_root("External removal", |project| {
        project.media.retain(|item| item.id != first);
        Ok(())
    })
    .unwrap();
    let before = app.root_project().clone();
    let undo = app.doc.editor.undo_id();
    for command in [
        Media::Remove,
        Media::Replace,
        Media::Relink,
        Media::AddToTimeline,
        Media::Preview,
    ] {
        assert!(!command.enabled(&app), "stale selected asset: {command:?}");
        command.execute(&mut app, &ctx);
    }
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
    assert!(app.root_project().media(second).is_some());
}

#[test]
fn replacement_requires_one_timeline_clip_unless_a_bin_asset_is_explicit() {
    use ct_app::ui::media_bin::commands::{Command as Media, selected_media};
    let (_, mut app) = editor();
    let (first, second, clips) = app
        .edit("Two assets", |project| {
            let first = project.new_media_id();
            project.media.push(media(first, "first"));
            let second = project.new_media_id();
            project.media.push(media(second, "second"));
            let mut clips = Vec::new();
            for (index, id) in [first, second].into_iter().enumerate() {
                clips.push(project.timeline.insert_clip(
                    0,
                    Clip::new(
                        Time::from_seconds(index as f64 * 2.0),
                        Time::from_seconds(2.0),
                        ClipSource::Media {
                            media: id,
                            video_stream: Some(0),
                            audio_stream: None,
                        },
                        Time::ZERO,
                        None,
                    ),
                )?);
            }
            Ok((first, second, clips))
        })
        .unwrap();
    app.state.selection = vec![clips[0]];
    assert_eq!(selected_media(&app), Some(first));
    assert!(Media::Replace.enabled(&app));
    app.state.selection = clips;
    assert_eq!(selected_media(&app), None);
    assert!(!Media::Replace.enabled(&app));
    assert!(!Media::Relink.enabled(&app));
    app.state.selected_media = Some(second);
    assert_eq!(selected_media(&app), Some(second));
    assert!(Media::Replace.enabled(&app));
    assert!(Media::Relink.enabled(&app));
}

#[test]
fn used_nested_and_matte_media_cannot_be_removed_by_explicit_tile_dispatch() {
    use ct_app::ui::media_bin::commands::Command as Media;
    let (ctx, mut app) = editor();
    let (recording, mask) = app
        .edit("Nested dependencies", |project| {
            let recording = project.new_media_id();
            project.media.push(media(recording, "nested"));
            let mask = project.new_media_id();
            project.media.push(media(mask, "mask"));
            let mut clip = Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Media {
                    media: recording,
                    video_stream: Some(0),
                    audio_stream: None,
                },
                Time::ZERO,
                None,
            );
            clip.effects.matte = Some(ct_model::matte::Matte {
                source: ct_model::matte::MatteSource::Media(mask),
                mode: ct_model::matte::MatteMode::Alpha,
            });
            let id = project.timeline.insert_clip(0, clip)?;
            project.timeline.group_clips(&[id])?;
            Ok((recording, mask))
        })
        .unwrap();
    let before = app.root_project().clone();
    let undo = app.doc.editor.undo_id();
    for id in [recording, mask] {
        assert!(!Media::Remove.enabled_for(&app, id));
        Media::Remove.execute_for(&mut app, &ctx, id);
    }
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
}

#[test]
fn workspace_and_clip_zoom_navigation_remain_available_under_ancestor_lock() {
    use ct_app::ui::{canvas::commands::Command as Canvas, zoom_pan::ZoomCommand};
    let (ctx, mut app) = editor();
    locked_child(&mut app);
    let id = app
        .project()
        .timeline
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .next()
        .unwrap()
        .id;
    app.state.selection = vec![id];
    let before = app.root_project().clone();
    let undo = app.doc.editor.undo_id();
    assert!(Canvas::Mode(CanvasMode::Pan).enabled(&app));
    Canvas::Mode(CanvasMode::Pan).execute(&mut app, &ctx);
    assert_eq!(app.state.canvas.mode, CanvasMode::Pan);
    assert!(!Canvas::ResetCrop.enabled(&app));
    assert!(ZoomCommand::Open.enabled(&app));
    ZoomCommand::Open.execute(&mut app);
    for command in [ZoomCommand::Fit, ZoomCommand::Remove, ZoomCommand::Suggest] {
        assert!(!command.enabled(&app));
        command.execute(&mut app);
    }
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
}
