use super::*;

#[test]
fn plain_root_style_geometry_and_editor_metadata_retain_audio_identity() {
    let old = project();
    let mut new = old.clone();
    new.settings.canvas = [1280, 720];
    new.settings.background = [12, 34, 56, 255];
    new.timeline.tracks[0].name = Some("Renamed".into());
    new.timeline.tracks[0].hidden = true;
    new.timeline.tracks[0].locked = true;
    new.timeline.tracks[0].height = Some(90);
    new.timeline.tracks[0].camera_exempt = true;
    new.timeline.tracks[0].clips[0].transform.opacity.value = 0.5;
    root_annotation(&mut new).style.fill = Some([23, 45, 67, 255]);
    root_annotation(&mut new).size = [320.0, 120.0];
    assert_both(&old, &new, true, "root visuals");
}

#[test]
fn nested_style_and_canvas_changes_retain_history_without_rendering_old_style() {
    let old = project();
    let mut new = old.clone();
    let group = group(&mut new.timeline.tracks[2].clips[0]);
    group.canvas = Some([1280, 720]);
    annotation(&mut group.timeline.tracks[1].clips[0])
        .style
        .fill = Some([91, 82, 73, 255]);
    group.timeline.tracks[1].clips[0].transform.scale.value = 0.5;
    group.timeline.tracks[0].clips[0].transform.position.value = [100.0, 30.0];
    assert_ne!(
        old, new,
        "the renderer must still receive the updated visual project"
    );
    assert_both(&old, &new, true, "nested visuals");
}

#[test]
fn visualizer_own_clock_and_row_move_do_not_retime_its_audio_owner() {
    let old = project();
    let mut new = old.clone();
    let mut moved = new.timeline.tracks[1].clips.remove(0);
    moved.start = Time::from_seconds(3.0);
    moved.source_in = Time::from_seconds(7.0);
    // Keep the serialized declaration ID when moving within its local timeline.
    new.timeline.tracks[0].clips.push(moved);
    let nested = &mut child(&mut new).tracks[1].clips[0];
    nested.start = Time::from_millis(200);
    nested.duration = Time::from_seconds(1.0);
    nested.source_in = Time::from_seconds(4.0);
    new.timeline.validate().unwrap();
    assert_both(
        &old,
        &new,
        true,
        "annotation timing is not its source owner clock",
    );
}

#[test]
fn audio_properties_on_non_audio_annotations_are_not_audible_changes() {
    let mut old = project();
    root_annotation(&mut old).kind = AnnotationKind::Shape(ShapeKind::Rectangle);
    let mut new = old.clone();
    new.timeline.tracks[1].clips[0].audio.pitch = 7.0;
    new.timeline.tracks[1].clips[0].audio.volume.value = 0.25;
    new.timeline.tracks[1].clips[0].audio.effects.compressor = Some(Default::default());
    assert_both(&old, &new, true, "unused annotation audio properties");
}

#[test]
fn equal_style_edits_to_adjacent_retimed_groups_keep_the_actual_continuation() {
    let old = paired_groups();
    let mut new = old.clone();
    for clip in &mut new.timeline.tracks[2].clips {
        annotation(&mut group(clip).timeline.tracks[1].clips[0])
            .style
            .fill = Some([1, 2, 3, 255]);
    }
    let clips = &new.timeline.tracks[2].clips;
    let layout =
        crate::timed_voice::layout(clips, 1, 48_000, new.settings.frame_rate.frame_duration());
    assert_eq!(layout.continues, Some(clips[0].id));
    assert_both(
        &old,
        &new,
        true,
        "equal visual edits preserve the real group joint",
    );
}

#[test]
fn one_sided_group_style_change_invalidates_when_it_changes_the_real_audio_joint() {
    let old = paired_groups();
    let clips = &old.timeline.tracks[2].clips;
    let before =
        crate::timed_voice::layout(clips, 1, 48_000, old.settings.frame_rate.frame_duration());
    assert_eq!(before.continues, Some(clips[0].id));
    let mut new = old.clone();
    annotation(&mut group(&mut new.timeline.tracks[2].clips[1]).timeline.tracks[1].clips[0])
        .style
        .fill = Some([3, 2, 1, 255]);
    let after = crate::timed_voice::layout(
        &new.timeline.tracks[2].clips,
        1,
        48_000,
        new.settings.frame_rate.frame_duration(),
    );
    assert_eq!(
        after.continues, None,
        "existing mixer uses full Group equality at a retimed joint"
    );
    assert_both(
        &old,
        &new,
        false,
        "real joint changed despite a visually motivated edit",
    );
}
