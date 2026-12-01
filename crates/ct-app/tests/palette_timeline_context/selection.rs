use super::*;

#[test]
fn deleting_an_audio_point_does_not_require_deleting_its_locked_linked_partner() {
    let mut h = harness();
    let (sound, partner) = app(&mut h)
        .edit("Envelope fixture", |project| {
            let mut audio = shape();
            audio.source = ClipSource::Media {
                media: ct_model::MediaId(1),
                video_stream: None,
                audio_stream: Some(0),
            };
            audio
                .audio
                .volume
                .set_at(Time::from_seconds(1.0), 0.4, true);
            let sound = project.timeline.insert_clip(0, audio)?;
            let partner = project.timeline.insert_clip(1, shape())?;
            project.timeline.link_clips(&[sound, partner])?;
            project.timeline.tracks[1].locked = true;
            Ok((sound, partner))
        })
        .unwrap();
    app(&mut h).state.selection = vec![sound, partner];
    app(&mut h).state.timeline.envelope.selected = Some((sound, 0));
    let before = app(&mut h).project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    let command = ct_app::palette_commands::Command::Action(Action::Delete);
    assert!(
        command.enabled(app(&mut h)),
        "Delete addresses the editable audio point"
    );
    let ctx = h.ctx.clone();
    command.execute(app(&mut h), &ctx);
    assert!(
        app(&mut h)
            .project()
            .timeline
            .clip(sound)
            .unwrap()
            .audio
            .volume
            .keyframes
            .is_empty()
    );
    assert_eq!(
        app(&mut h).project().timeline.clip(partner),
        before.timeline.clip(partner)
    );
    assert_eq!(app(&mut h).project().timeline.all_clip_ids().len(), 2);
    app(&mut h).state.run(Action::Undo);
    h.run();
    assert_eq!(app(&mut h).project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
}

#[test]
fn mixed_unlinked_selection_splits_unlocked_clips_but_atomic_deletion_is_disabled() {
    let mut h = harness();
    let ids = app(&mut h)
        .edit("Mixed fixture", |project| {
            let ids = vec![
                project.timeline.insert_clip(0, shape())?,
                project.timeline.insert_clip(1, shape())?,
            ];
            project.timeline.tracks[1].locked = true;
            Ok(ids)
        })
        .unwrap();
    app(&mut h).state.selection = ids;
    app(&mut h).state.playhead = Time::from_seconds(2.0);
    h.run_steps(3);
    h.run();
    let before = app(&mut h).project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    let target = point(&mut h, 0);
    popup(&mut h, target);
    for action in [Action::Cut, Action::Delete, Action::RippleDelete] {
        assert!(
            h.get_by_role_and_label(egui::accesskit::Role::Button, &label(action))
                .accesskit_node()
                .is_disabled(),
            "atomic {action:?}"
        );
        assert!(!ct_app::palette_commands::Command::Action(action).enabled(app(&mut h)));
    }
    let split_label = label(Action::Split);
    let split = h.get_by_role_and_label(egui::accesskit::Role::Button, &split_label);
    assert!(!split.accesskit_node().is_disabled());
    split.click();
    h.run();
    assert_eq!(app(&mut h).project().timeline.tracks[0].clips.len(), 2);
    assert_eq!(
        app(&mut h).project().timeline.tracks[1],
        before.timeline.tracks[1]
    );
    app(&mut h).state.run(Action::Undo);
    h.run();
    assert_eq!(app(&mut h).project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
}

#[test]
fn an_explicitly_linked_locked_partner_disables_split_from_the_unlocked_clip() {
    let mut h = harness();
    let selected = app(&mut h)
        .edit("Linked fixture", |project| {
            let a = project.timeline.insert_clip(0, shape())?;
            let b = project.timeline.insert_clip(1, shape())?;
            project.timeline.link_clips(&[a, b])?;
            project.timeline.tracks[1].locked = true;
            Ok(a)
        })
        .unwrap();
    app(&mut h).state.selection = vec![selected];
    app(&mut h).state.playhead = Time::from_seconds(2.0);
    h.run_steps(3);
    h.run();
    let before = app(&mut h).project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    let target = point(&mut h, 0);
    popup(&mut h, target);
    let menu_disabled = h
        .get_by_role_and_label(egui::accesskit::Role::Button, &label(Action::Split))
        .accesskit_node()
        .is_disabled();
    let palette_disabled =
        !ct_app::palette_commands::Command::Action(Action::Split).enabled(app(&mut h));
    assert_eq!((menu_disabled, palette_disabled), (true, true));
    assert_eq!(app(&mut h).project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
}

#[test]
fn splitting_at_the_playhead_without_selection_still_validates_explicit_locked_partners() {
    let mut h = harness();
    app(&mut h)
        .edit("Linked playhead fixture", |project| {
            let a = project.timeline.insert_clip(0, shape())?;
            let b = project.timeline.insert_clip(1, shape())?;
            project.timeline.link_clips(&[a, b])?;
            project.timeline.tracks[1].locked = true;
            Ok(())
        })
        .unwrap();
    app(&mut h).state.selection.clear();
    app(&mut h).state.playhead = Time::from_seconds(2.0);
    let before = app(&mut h).project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    let command = ct_app::palette_commands::Command::Action(Action::Split);
    assert!(
        !command.enabled(app(&mut h)),
        "playhead candidates must expand their edit links before lock validation"
    );
    let ctx = h.ctx.clone();
    command.execute(app(&mut h), &ctx);
    assert_eq!(app(&mut h).project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
}

#[test]
fn faster_and_slower_range_aliases_share_the_named_commands_locked_partner_guard() {
    let mut h = harness();
    app(&mut h)
        .edit("Linked range fixture", |project| {
            let a = project.timeline.insert_clip(0, shape())?;
            let b = project.timeline.insert_clip(1, shape())?;
            project.timeline.link_clips(&[a, b])?;
            project.timeline.tracks[1].locked = true;
            Ok(())
        })
        .unwrap();
    app(&mut h).state.timeline.range = Some((Time::from_seconds(1.0), Time::from_seconds(3.0)));
    let before = app(&mut h).project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    for (action, named) in [
        (Action::SpeedUp, ui::speed::commands::Command::RangeDouble),
        (Action::SlowDown, ui::speed::commands::Command::RangeHalf),
    ] {
        assert!(!named.enabled(app(&mut h)));
        let command = ct_app::palette_commands::Command::Action(action);
        assert!(
            !command.enabled(app(&mut h)),
            "{action:?} must share named range eligibility"
        );
        let ctx = h.ctx.clone();
        command.execute(app(&mut h), &ctx);
    }
    assert_eq!(app(&mut h).project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
}

#[test]
fn freeze_frame_rejects_a_video_with_an_explicitly_linked_locked_audio_partner() {
    let mut h = harness();
    let selected = app(&mut h)
        .edit("Linked freeze fixture", |project| {
            let mut video = shape();
            video.source = ClipSource::Media {
                media: ct_model::MediaId(1),
                video_stream: Some(0),
                audio_stream: None,
            };
            video.source_len = Some(video.duration);
            let mut audio = shape();
            audio.source = ClipSource::Media {
                media: ct_model::MediaId(1),
                video_stream: None,
                audio_stream: Some(1),
            };
            audio.source_len = Some(audio.duration);
            let a = project.timeline.insert_clip(0, video)?;
            let b = project.timeline.insert_clip(1, audio)?;
            project.timeline.link_clips(&[a, b])?;
            project.timeline.tracks[1].locked = true;
            Ok(a)
        })
        .unwrap();
    app(&mut h).state.selection = vec![selected];
    app(&mut h).state.playhead = Time::from_seconds(2.0);
    let before = app(&mut h).project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    let command = ct_app::palette_commands::Command::Action(Action::FreezeFrame);
    assert!(
        !command.enabled(app(&mut h)),
        "freezing must validate its explicit linked partner"
    );
    let ctx = h.ctx.clone();
    command.execute(app(&mut h), &ctx);
    assert_eq!(app(&mut h).project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
}
