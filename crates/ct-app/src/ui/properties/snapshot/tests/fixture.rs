use super::*;

pub(super) fn fixture() -> (Context, EditorApp, ClipId, ClipId) {
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(
        &ctx,
        Settings {
            language: Some(ct_i18n::Language::English),
            ..Default::default()
        },
        None,
        None,
    );
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(1);
    let duration = Time::from_millis(4000);
    let mut color = Clip::new(
        Time::ZERO,
        duration,
        ClipSource::Color([40, 80, 120, 255]),
        Time::ZERO,
        None,
    );
    color.name = Some("Actual selected color".into());
    color.markers.push(ClipMarker {
        id: MarkerId(1),
        source_time: Time::from_millis(1000),
        label: "Stored marker payload".into(),
    });
    let child_color = color.clone();
    let id = project.timeline.insert_clip(0, color).unwrap();
    let mut child = Timeline::with_tracks(1);
    let child_id = child.insert_clip(0, child_color).unwrap();
    assert_eq!(id, child_id);
    let group = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::from_millis(6000),
                duration,
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(duration),
            ),
        )
        .unwrap();
    project
        .timeline
        .add_marker(Time::from_millis(500), "Outside selected clip");
    project.timeline.validate().unwrap();
    app.doc = Document::new(project, None);
    app.state.selection = vec![id];
    app.settings.show_properties = true;
    (ctx, app, id, group)
}

pub(super) fn stamp(app: &EditorApp) -> (u64, u64, u64, Vec<ClipId>) {
    (
        app.doc.instance_id(),
        app.doc.editor.identity_epoch(),
        app.doc.editor.revision(),
        app.doc.editor.path().to_vec(),
    )
}

pub(super) fn change_name(project: &mut Project, id: ClipId, name: &str) {
    let at = project.timeline.find(id).unwrap();
    project.timeline.tracks[at.track].clips[at.index].name = Some(name.into());
}

pub(super) fn app_frame(ctx: &Context, app: &mut EditorApp) {
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1200.0, 1000.0),
            )),
            ..Default::default()
        },
        |ui| app.show(ui),
    );
    output.textures_delta.clear();
}
