use super::*;

pub(super) fn run() {
    let mut h = fresh();
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(3);
    let anchor = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::from_seconds(1.0),
                Time::from_seconds(3.0),
                ClipSource::Color([40, 80, 120, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project.timeline.tracks[0].clips[0].name = Some("ASCII selected anchor".into());
    let mut bridge_clip = Clip::new(
        Time::from_seconds(1.0),
        Time::from_seconds(3.0),
        ClipSource::Color([120, 80, 40, 255]),
        Time::ZERO,
        None,
    );
    bridge_clip.name = Some("ASCII recording bridge".into());
    let bridge = project.timeline.insert_clip(1, bridge_clip).unwrap();
    let recording = project.timeline.new_link_id();
    let sync = project.timeline.new_sync_group_id();
    for track in &mut project.timeline.tracks[..2] {
        track.clips[0].link = Some(recording);
        track.clips[0].sync_group = Some(sync);
    }
    let partner = project
        .timeline
        .insert_clip(
            2,
            Clip::new(
                Time::from_seconds(1.0),
                Time::from_seconds(3.0),
                ClipSource::Annotation(Box::new(Annotation::text(CJK))),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    // Direct explicit links expand selection. A recording bridge reaches the
    // locked explicit partner without selecting it, as in the real relationship UI.
    project.timeline.link_clips(&[bridge, partner]).unwrap();
    project.timeline.tracks[2].locked = true;
    project.timeline.validate().unwrap();
    assert_eq!(
        project.timeline.edit_group_ids(&[anchor]),
        [anchor, bridge, partner]
    );
    app(&mut h).doc = ct_app::document::Document::new(project, None);
    app(&mut h).state.selection = vec![anchor];
    app(&mut h).state.playhead = Time::ZERO;
    let before = Snapshot::of(app(&mut h));
    view(&mut h, 120.0, 0.0);
    settle(&mut h);
    assert_ne!(anchor, partner);
    before.check(app(&mut h));
    let accessible = label(CJK);
    let node = h.get_by_role_and_label(Role::Button, &accessible);
    assert!(node.rect().is_positive() && h.ctx.viewport_rect().contains_rect(node.rect()));
    let raw = node.accesskit_node();
    assert_eq!(raw.toggled(), Some(egui::accesskit::Toggled::False));
    let description = raw
        .description()
        .expect("locked relationship remains accessible");
    assert!(description.starts_with(&ct_i18n::tr("timeline-linked-locked")));
    assert!(description.contains(&ct_i18n::tr("timeline-linked-scope")));
    assert!(description.contains(&ct_i18n::tr("timeline-linked-locked-hint")));
    let shown = format!("{} {CJK}", egui_phosphor::regular::LINK);
    assert!(
        painted(&h, &shown, node.rect()),
        "the actual linked display name is painted"
    );
    assert!(h.query_by_role(Role::MultilineTextInput).is_none());
    demand(
        &h,
        true,
        "visible locked unselected linked annotation requests glyphs",
    );
    before.check(app(&mut h));
    screenshot(&mut h, "phase13-annotation-linked-locked-font-en");
}
