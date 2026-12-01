use ct_model::matte::{Matte, MatteMode, MatteSource};
use ct_model::{Clip, ClipSource, Group, Project, Speed, Time, Timeline};

fn t(s: f64) -> Time {
    Time::from_seconds(s)
}
fn color(start: f64, duration: f64) -> Clip {
    Clip::new(
        t(start),
        t(duration),
        ClipSource::Color([255; 4]),
        Time::ZERO,
        None,
    )
}
fn nested(timeline: &Timeline, id: ct_model::ClipId) -> &Timeline {
    timeline.at_path(&[id]).unwrap()
}

#[test]
fn group_preserves_local_times_track_properties_and_roundtrip() {
    let mut p = Project::default();
    let a = p.timeline.insert_clip(0, color(2.0, 4.0)).unwrap();
    let b = p.timeline.insert_clip(1, color(3.0, 2.0)).unwrap();
    p.timeline.tracks[0].volume = 0.4;
    p.timeline.tracks[1].hidden = true;
    let group = p.timeline.group_clips(&[a, b]).unwrap();
    let clip = p.timeline.clip(group).unwrap();
    assert_eq!((clip.start, clip.duration), (t(2.0), t(4.0)));
    let child = nested(&p.timeline, group);
    assert_eq!(child.clip(a).unwrap().start, Time::ZERO);
    assert_eq!(child.clip(b).unwrap().start, t(1.0));
    assert_eq!(child.tracks[0].volume, 0.4);
    assert!(child.tracks[1].hidden);
    assert_eq!(p.required_version(), 4);
    let json = p.to_json(None).unwrap();
    assert_eq!(Project::from_json(&json, None).unwrap(), p);
    p.timeline.ungroup_clip(group).unwrap();
    assert_eq!(p.required_version(), 1);
    assert_eq!(p.timeline.clips_recursive().len(), 2);
    assert!(
        p.timeline
            .clips_recursive()
            .iter()
            .any(|c| c.start == t(3.0))
    );
    p.timeline.validate().unwrap();
}

#[test]
fn interleaved_selection_and_external_matte_fail_atomically() {
    let mut timeline = Timeline::with_tracks(3);
    let a = timeline.insert_clip(0, color(0.0, 4.0)).unwrap();
    timeline.insert_clip(1, color(0.0, 4.0)).unwrap();
    let b = timeline.insert_clip(2, color(0.0, 4.0)).unwrap();
    let before = timeline.clone();
    assert!(timeline.group_clips(&[a, b]).is_err());
    assert_eq!(timeline, before);
    timeline.tracks[2].clips[0].effects.matte = Some(Matte {
        source: MatteSource::Track(timeline.tracks[1].id),
        mode: MatteMode::Alpha,
    });
    let before = timeline.clone();
    assert!(timeline.group_clips(&[b]).is_err());
    assert_eq!(timeline, before);
}

#[test]
fn retimed_adjacent_audio_must_stay_together_when_grouped() {
    let mut timeline = Timeline::with_tracks(1);
    let source = ClipSource::Media {
        media: ct_model::MediaId(1),
        video_stream: None,
        audio_stream: Some(0),
    };
    let mut left = Clip::new(Time::ZERO, t(1.0), source.clone(), Time::ZERO, Some(t(8.0)));
    left.speed = Speed::from_factor(2.0);
    let mut right = Clip::new(t(1.0), t(1.0), source, t(2.0), Some(t(8.0)));
    right.speed = Speed::from_factor(2.0);
    let a = timeline.insert_clip(0, left).unwrap();
    let b = timeline.insert_clip(0, right).unwrap();
    let before = timeline.clone();
    assert!(timeline.group_clips(&[a]).is_err());
    assert_eq!(timeline, before);
    assert!(timeline.group_clips(&[a, b]).is_ok());
}

#[test]
fn copy_instances_remap_internal_matte_and_link_ids() {
    let mut timeline = Timeline::with_tracks(2);
    let a = timeline.insert_clip(0, color(0.0, 4.0)).unwrap();
    let b = timeline.insert_clip(1, color(0.0, 4.0)).unwrap();
    let link = timeline.new_link_id();
    timeline.tracks[0].clips[0].link = Some(link);
    timeline.tracks[1].clips[0].link = Some(link);
    let sync_group = timeline.new_sync_group_id();
    timeline.tracks[0].clips[0].sync_group = Some(sync_group);
    timeline.tracks[1].clips[0].sync_group = Some(sync_group);
    timeline.tracks[1].clips[0].effects.matte = Some(Matte {
        source: MatteSource::Track(timeline.tracks[0].id),
        mode: MatteMode::Luma,
    });
    let group = timeline.group_clips(&[a, b]).unwrap();
    let original = nested(&timeline, group).clone();
    let copy = timeline.copy_clips(&[group]);
    let pasted = timeline.paste(&copy, t(5.0), 0).unwrap()[0];
    let child = nested(&timeline, pasted);
    assert_ne!(child.tracks[0].id, original.tracks[0].id);
    assert_ne!(child.tracks[0].clips[0].id, a);
    assert_ne!(child.tracks[0].clips[0].link, Some(link));
    assert_eq!(child.tracks[0].clips[0].link, child.tracks[1].clips[0].link);
    let copied = child.tracks[0].clips[0].sync_group;
    assert!(copied.is_some() && copied != Some(sync_group));
    assert_eq!(copied, child.tracks[1].clips[0].sync_group);
    assert_eq!(
        child.tracks[1].clips[0].effects.matte.unwrap().source,
        MatteSource::Track(child.tracks[0].id)
    );
}

#[test]
fn group_clock_supports_speed_and_trimmed_ungroup() {
    let mut timeline = Timeline::with_tracks(1);
    let a = timeline.insert_clip(0, color(0.0, 4.0)).unwrap();
    let id = timeline.group_clips(&[a]).unwrap();
    assert!(timeline.clip(id).unwrap().can_change_speed());
    let r = timeline.find(id).unwrap();
    let group = &mut timeline.tracks[r.track].clips[r.index];
    group.source_in = t(1.0);
    group.speed = Speed::from_factor(2.0);
    group.duration = t(1.0);
    let ids = timeline.ungroup_clip(id).unwrap();
    let flattened = timeline.clip(ids[0]).unwrap();
    assert_eq!(flattened.duration, t(1.0));
    assert_eq!(flattened.source_in, t(1.0));
    timeline.validate().unwrap();
}

#[test]
fn transformed_ungroup_is_rejected_without_changes() {
    let mut timeline = Timeline::with_tracks(1);
    let a = timeline.insert_clip(0, color(0.0, 4.0)).unwrap();
    let id = timeline.group_clips(&[a]).unwrap();
    let r = timeline.find(id).unwrap();
    timeline.tracks[r.track].clips[r.index]
        .transform
        .opacity
        .value = 0.5;
    let before = timeline.clone();
    assert!(timeline.ungroup_clip(id).is_err());
    assert_eq!(timeline, before);
}

#[test]
fn recursive_media_usage_and_depth_are_checked() {
    let mut child = Timeline::with_tracks(1);
    let mut clip = color(0.0, 1.0);
    clip.effects.matte = Some(Matte {
        source: MatteSource::Media(ct_model::MediaId(42)),
        mode: MatteMode::Alpha,
    });
    child.insert_clip(0, clip).unwrap();
    let mut p = Project::default();
    p.timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                t(1.0),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(t(1.0)),
            ),
        )
        .unwrap();
    assert!(p.is_media_used(ct_model::MediaId(42)));
    for _ in 0..ct_model::timeline::MAX_GROUP_DEPTH {
        let mut next = Timeline::with_tracks(1);
        next.insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                t(1.0),
                ClipSource::Group(Box::new(Group::new(p.timeline))),
                Time::ZERO,
                Some(t(1.0)),
            ),
        )
        .unwrap();
        p.timeline = next;
    }
    assert!(p.timeline.validate().is_err());
    assert!(p.to_json(None).is_err());
}

fn animated_group() -> (Timeline, ct_model::ClipId) {
    let mut timeline = Timeline::with_tracks(1);
    let mut clip = color(0.0, 4.0);
    clip.transform.opacity.set_at(Time::ZERO, 0.0, true);
    clip.transform.opacity.set_at(t(4.0), 1.0, true);
    let id = timeline.insert_clip(0, clip).unwrap();
    timeline
        .captions
        .add(t(1.0), t(3.0), "Nested caption".into());
    let group = timeline.group_clips(&[id]).unwrap();
    (timeline, group)
}

#[test]
fn captions_split_at_group_boundaries_and_ungroup_preserves_times() {
    let mut timeline = Timeline::with_tracks(1);
    let clip = timeline.insert_clip(0, color(2.0, 2.0)).unwrap();
    timeline.captions.add(t(1.0), t(5.0), "Spanning".into());
    timeline.add_marker(t(3.0), "Chapter");
    let group = timeline.group_clips(&[clip]).unwrap();
    assert_eq!(
        timeline
            .captions
            .cues
            .iter()
            .map(|c| (c.start, c.end))
            .collect::<Vec<_>>(),
        [(t(1.0), t(2.0)), (t(4.0), t(5.0))]
    );
    let child = nested(&timeline, group);
    assert_eq!(
        (child.captions.cues[0].start, child.captions.cues[0].end),
        (Time::ZERO, t(2.0))
    );
    assert_eq!(timeline.markers[0].time, t(3.0));
    timeline.ungroup_clip(group).unwrap();
    assert_eq!(
        timeline
            .captions
            .cues
            .iter()
            .map(|c| (c.start, c.end))
            .collect::<Vec<_>>(),
        [(t(1.0), t(2.0)), (t(2.0), t(4.0)), (t(4.0), t(5.0))]
    );
    timeline.validate().unwrap();
}

#[test]
fn split_speed_range_ripple_and_freeze_preserve_nested_source_clocks() {
    let (original, id) = animated_group();
    let child = nested(&original, id).clone();
    let mut timeline = original.clone();
    timeline
        .set_speed(&[id], Speed::from_factor(2.0), None)
        .unwrap();
    assert_eq!(timeline.clip(id).unwrap().source_time(t(0.75)), t(1.5));
    assert_eq!(nested(&timeline, id), &child);
    let right = timeline.split(&[id], t(1.0)).unwrap()[0];
    assert_eq!(timeline.clip(right).unwrap().source_time(t(1.5)), t(3.0));
    assert_eq!(nested(&timeline, right), &child);

    let mut timeline = original.clone();
    timeline
        .speed_range(t(1.0), t(3.0), Speed::from_factor(2.0), None, None)
        .unwrap();
    let at = timeline
        .tracks
        .iter()
        .flat_map(|t| &t.clips)
        .find(|c| c.contains(t(1.5)))
        .unwrap();
    assert_eq!(at.source_time(t(1.5)), t(2.0));
    timeline.validate().unwrap();

    let mut timeline = original.clone();
    timeline.delete_range(t(1.0), t(2.0), None, true).unwrap();
    let at = timeline
        .tracks
        .iter()
        .flat_map(|t| &t.clips)
        .find(|c| c.contains(t(1.5)))
        .unwrap();
    assert_eq!(at.source_time(t(1.5)), t(2.5));

    let mut timeline = original;
    let still = timeline.freeze_frame(t(1.0), t(2.0)).unwrap()[0];
    assert!(timeline.clip(still).unwrap().is_still());
    assert_eq!(timeline.clip(still).unwrap().source_time(t(2.5)), t(1.0));
    assert_eq!(nested(&timeline, still), &child);
    let tail = timeline
        .tracks
        .iter()
        .flat_map(|t| &t.clips)
        .find(|c| c.contains(t(3.5)))
        .unwrap();
    assert_eq!(tail.source_time(t(3.5)), t(1.5));
    timeline.validate().unwrap();
}

#[test]
fn hold_and_trim_a_group_keep_nested_caption_and_animation_time() {
    let (mut timeline, id) = animated_group();
    let still = timeline
        .hold_frame(id, ct_model::Edge::End, t(2.0), ct_model::FrameRate::FPS_30)
        .unwrap();
    assert!(timeline.clip(still).unwrap().is_still());
    assert!(timeline.clip(still).unwrap().source_in < t(4.0));
    assert_eq!(nested(&timeline, id), nested(&timeline, still));
    timeline.trim_start(id, t(1.0)).unwrap();
    assert_eq!(timeline.clip(id).unwrap().source_time(t(1.5)), t(1.5));
    assert!(nested(&timeline, id).captions.cues[0].contains(t(1.5)));
    timeline.validate().unwrap();
}

#[test]
fn magnetic_selection_requires_gapless_child_and_parent_without_repacking() {
    let mut timeline = Timeline::with_tracks(1);
    let a = timeline.insert_clip(0, color(0.0, 1.0)).unwrap();
    let b = timeline.insert_clip(0, color(1.0, 1.0)).unwrap();
    timeline.tracks[0].magnetic = true;
    let before = timeline.clone();
    assert!(timeline.group_clips(&[a]).is_err());
    assert_eq!(timeline, before);
    let group = timeline.group_clips(&[b]).unwrap();
    assert!(nested(&timeline, group).tracks[0].magnetic);
    assert_eq!(timeline.clip(a).unwrap().start, Time::ZERO);
    assert_eq!(timeline.clip(group).unwrap().start, t(1.0));
    timeline.validate().unwrap();
}

#[test]
fn group_edit_navigation_and_ungroup_have_independent_undo_steps() {
    let mut p = Project::default();
    let id = p.timeline.insert_clip(0, color(0.0, 4.0)).unwrap();
    let original = p.clone();
    let mut editor = ct_model::Editor::new(p);
    let group = editor
        .apply("Group", |p| p.timeline.group_clips(&[id]))
        .unwrap();
    let grouped = editor.project().clone();
    editor
        .apply("Child edit", |p| {
            p.timeline
                .at_path_mut(&[group])
                .unwrap()
                .trim_end(id, t(2.0))
        })
        .unwrap();
    let edited = editor.project().clone();
    editor
        .apply("Ungroup", |p| p.timeline.ungroup_clip(group))
        .unwrap();
    editor.undo();
    assert_eq!(editor.project(), &edited);
    editor.undo();
    assert_eq!(editor.project(), &grouped);
    editor.undo();
    assert_eq!(editor.project(), &original);
    editor.redo();
    assert_eq!(editor.project(), &grouped);
}

#[test]
fn nested_canvas_and_length_refresh_follow_untouched_wrappers_only() {
    let (mut timeline, id) = animated_group();
    assert_eq!(
        timeline.canvas_at_path(&[id], [1920, 1080]),
        Some([1920, 1080])
    );
    let r = timeline.find(id).unwrap();
    if let ClipSource::Group(group) = &mut timeline.tracks[r.track].clips[r.index].source {
        group.canvas = Some([720, 1280]);
    }
    assert_eq!(
        timeline.canvas_at_path(&[id], [1920, 1080]),
        Some([720, 1280])
    );
    timeline.at_path_mut(&[id]).unwrap().captions.cues.clear();
    timeline.at_path_mut(&[id]).unwrap().tracks[0].clips[0].duration = t(6.0);
    timeline.refresh_group_lengths();
    assert_eq!(timeline.clip(id).unwrap().duration, t(6.0));
    timeline.trim_end(id, t(3.0)).unwrap();
    timeline.at_path_mut(&[id]).unwrap().tracks[0].clips[0].duration = t(8.0);
    timeline.refresh_group_lengths();
    assert_eq!(timeline.clip(id).unwrap().duration, t(3.0));
    assert_eq!(timeline.clip(id).unwrap().source_len, Some(t(8.0)));
    timeline.at_path_mut(&[id]).unwrap().tracks[0].clips[0].duration = t(1.0);
    timeline.refresh_group_lengths();
    timeline.at_path_mut(&[id]).unwrap().tracks[0].clips[0].duration = t(9.0);
    timeline.refresh_group_lengths();
    assert_eq!(
        timeline.clip(id).unwrap().duration,
        t(3.0),
        "shrinking then extending children must not erase an intentional trim"
    );
}

#[test]
fn nested_lut_paths_are_relative_and_restored_on_project_load() {
    let (timeline, id) = animated_group();
    let mut p = Project::default();
    p.timeline = timeline;
    let dir = std::env::temp_dir().join("ct-group-paths");
    let path = dir.join("look.cube");
    p.timeline.at_path_mut(&[id]).unwrap().tracks[0].clips[0]
        .effects
        .lut = Some(ct_model::effects::LutFilter {
        path: path.clone(),
        strength: 1.0,
    });
    let json = p.to_json(Some(&dir)).unwrap();
    assert!(json.contains("look.cube"));
    let loaded = Project::from_json(&json, Some(&dir)).unwrap();
    assert_eq!(loaded, p);
    assert!(loaded.missing_effect_files().contains(&path));
}

#[test]
fn deepest_supported_group_roundtrips_and_invalid_child_is_rejected() {
    let mut p = Project::default();
    p.timeline.insert_clip(0, color(0.0, 1.0)).unwrap();
    for _ in 0..ct_model::timeline::MAX_GROUP_DEPTH {
        let mut next = Timeline::with_tracks(1);
        next.insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                t(1.0),
                ClipSource::Group(Box::new(Group::new(p.timeline))),
                Time::ZERO,
                Some(t(1.0)),
            ),
        )
        .unwrap();
        p.timeline = next;
    }
    p.timeline.validate().unwrap();
    let json = p.to_json(None).unwrap();
    assert!(!json.contains("\"canvas\": null"));
    assert_eq!(Project::from_json(&json, None).unwrap(), p);
    let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
    value["timeline"]["tracks"][0]["clips"][0]["source"]["Group"]["canvas"] =
        serde_json::json!([0, 1080]);
    assert!(Project::from_json(&value.to_string(), None).is_err());
}

#[test]
fn ungroup_refuses_a_pair_cut_exactly_at_the_group_in_point() {
    use ct_model::transition::{Transition, TransitionKind};
    let mut timeline = Timeline::with_tracks(1);
    let a = timeline.insert_clip(0, color(0.0, 2.0)).unwrap();
    let b = timeline.insert_clip(0, color(2.0, 2.0)).unwrap();
    let fade = Some(Transition {
        easing: None,
        kind: TransitionKind::Fade,
        duration: t(1.0),
    });
    timeline.tracks[0].clips[0].transitions.end = fade;
    timeline.tracks[0].clips[1].transitions.start = fade;
    let group = timeline.group_clips(&[a, b]).unwrap();
    timeline.trim_start(group, t(2.0)).unwrap();
    let before = timeline.clone();
    assert!(timeline.ungroup_clip(group).is_err());
    assert_eq!(timeline, before);
}

#[test]
fn ungroup_moves_nested_markers_and_preserves_track_audio_properties() {
    let (mut timeline, id) = animated_group();
    let child = timeline.at_path_mut(&[id]).unwrap();
    child.add_marker(t(1.0), "Inside");
    child.tracks[0].volume = 0.25;
    let r = timeline.find(id).unwrap();
    timeline.tracks[r.track].volume = 0.5;
    timeline.tracks[r.track].muted = true;
    let ids = timeline.ungroup_clip(id).unwrap();
    let r = timeline.find(ids[0]).unwrap();
    assert_eq!(timeline.tracks[r.track].volume, 0.125);
    assert!(timeline.tracks[r.track].muted);
    assert_eq!(
        (timeline.markers[0].time, timeline.markers[0].label.as_str()),
        (t(1.0), "Inside")
    );
}

#[test]
fn strict_asset_validation_checks_nested_mattes_sources_and_duplicate_media_ids() {
    let (timeline, id) = animated_group();
    let mut p = Project::default();
    p.timeline = timeline;
    p.timeline.at_path_mut(&[id]).unwrap().tracks[0].clips[0]
        .effects
        .matte = Some(Matte {
        source: MatteSource::Media(ct_model::MediaId(9)),
        mode: MatteMode::Alpha,
    });
    assert!(p.validate_media_references().is_err());
    let media = ct_model::MediaItem {
        id: ct_model::MediaId(9),
        path: "missing.png".into(),
        name: "Missing picture".into(),
        cursor: None,
        info: ct_model::MediaInfo {
            duration: Time::ZERO,
            container: "png".into(),
            video: vec![],
            audio: vec![],
            file_size: 0,
            is_still_image: true,
        },
        provenance: None,
    };
    p.media.push(media.clone());
    p.validate_media_references().unwrap();
    p.media.push(media);
    assert!(p.validate_media_references().is_err());
    p.media.pop();
    p.timeline.at_path_mut(&[id]).unwrap().tracks[0].clips[0].source = ClipSource::Media {
        media: ct_model::MediaId(10),
        video_stream: Some(0),
        audio_stream: None,
    };
    assert!(p.validate_media_references().is_err());
}
