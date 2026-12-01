//! Generated global0 video/global1+2 audio binding witness. No new picker.
use super::*;
use ct_model::{ClipSource, Speed};
use std::process::Command;

fn run_mux(fixture: &Fixture) -> PathBuf {
    let output = fixture.directory.path().join("two-audio-streams.mkv");
    let mut command = Command::new(crate::ffmpeg_tools::tool("ffmpeg"));
    command
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostdin",
            "-n",
            "-f",
            "lavfi",
            "-i",
            "color=black:size=16x16:rate=25:duration=6",
        ])
        .arg("-i")
        .arg(&fixture.paths[0])
        .arg("-i")
        .arg(&fixture.paths[1])
        .args([
            "-map",
            "0:v:0",
            "-map",
            "1:a:0",
            "-map",
            "2:a:0",
            "-c:v",
            "ffv1",
            "-c:a",
            "copy",
            "-avoid_negative_ts",
            "disabled",
        ])
        .arg(&output);
    std::fs::write(
        fixture.directory.path().join("mux-command.txt"),
        format!("{command:?}\n"),
    )
    .unwrap();
    let result = command.output().unwrap();
    std::fs::write(
        fixture.directory.path().join("mux-stdout.log"),
        &result.stdout,
    )
    .unwrap();
    std::fs::write(
        fixture.directory.path().join("mux-stderr.log"),
        &result.stderr,
    )
    .unwrap();
    assert!(
        result.status.success(),
        "generated multistream mux precondition: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    output
}

fn app_from_mux(path: &std::path::Path) -> (Context, EditorApp, identity::Roles) {
    let actual = ct_media::probe(path).unwrap();
    assert_eq!(actual.video.len(), 1);
    assert_eq!(actual.video[0].index, 0);
    assert_eq!(actual.audio.len(), 2);
    assert_eq!(
        actual
            .audio
            .iter()
            .map(|stream| (stream.index, stream.channels, stream.sample_rate))
            .collect::<Vec<_>>(),
        [(1, 1, 16_000), (2, 1, 16_000)]
    );
    assert_eq!(actual.duration, Time::from_millis(6000));
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    app.import_files(vec![path.into()]);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        paint(&mut app, &ctx);
        if app.root_project().media.len() == 1
            && app
                .media
                .get(app.root_project().media[0].id)
                .is_some_and(|entry| {
                    entry.status == crate::media_library::EntryStatus::Ready
                        && entry.waveform.is_some()
                })
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "actual multistream Files import must reach Ready"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(app.root_project().media[0].info, actual);
    let media = app.root_project().media[0].id;
    app.edit("Generated multistream tracks", |project| {
        while project.timeline.tracks.len() < 2 {
            project.timeline.add_track(project.timeline.tracks.len());
        }
        for track in &mut project.timeline.tracks {
            track.magnetic = false;
        }
        Ok(())
    })
    .unwrap();
    let reference = app
        .add_media_to_timeline(media, 0, Time::from_millis(1000))
        .unwrap();
    let target = app
        .add_media_to_timeline(media, 1, Time::from_millis(2000))
        .unwrap();
    for id in [reference, target] {
        assert_eq!(
            app.project().timeline.clip(id).unwrap().source,
            ClipSource::Media {
                media,
                video_stream: Some(0),
                audio_stream: Some(1)
            }
        );
    }
    // Execute the installed source-binding action on the selected target. This is
    // neither a new chooser implementation nor a pointer/popup acceptance claim.
    app.set_selection(vec![target]);
    let choice = crate::ui::audio_stream::Request::capture(&app).unwrap();
    assert!(choice.execute(&mut app, 2));
    assert_eq!(
        app.project().timeline.clip(target).unwrap().source,
        ClipSource::Media {
            media,
            video_stream: Some(0),
            audio_stream: Some(2)
        }
    );
    app.set_selection(vec![reference, target]);
    let roles = identity::Roles { reference, target };
    assign(&mut app, roles);
    (ctx, app, roles)
}

#[test]
fn actual_global_audio_one_and_two_drive_distinct_inputs_and_one_undo_alignment() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new(4800);
    let path = run_mux(&fixture);
    let bytes = std::fs::read(&path).unwrap();
    let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
    let (reference_words, rest) = fixture.bytes[0][44..].as_chunks::<2>();
    assert!(rest.is_empty());
    let reference: Vec<f32> = reference_words
        .iter()
        .map(|word| f32::from(i16::from_le_bytes(*word)) / 32_768.0)
        .collect();
    let (target_words, rest) = fixture.bytes[1][44..].as_chunks::<4>();
    assert!(rest.is_empty());
    let target: Vec<f32> = target_words
        .iter()
        .map(|word| f32::from_le_bytes(*word))
        .collect();
    assert_ne!(reference, target);
    assert_eq!(target[4800..], reference[..91_200]);
    for (global, expected) in [(1, &reference), (2, &target)] {
        let prepared = ct_engine::audio_alignment::read_audio(
            &path,
            global,
            Time::ZERO..Time::from_millis(6000),
            &|| false,
        )
        .unwrap();
        prepared.validate().unwrap();
        assert_eq!(
            &prepared.samples, expected,
            "literal PCM for GLOBAL audio{global}"
        );
        assert_eq!(
            prepared.origin,
            Time::ZERO,
            "observed fixture-relative source origin, not a global policy"
        );
        assert_eq!(prepared.frames, 96_000);
        assert_eq!(prepared.source_frames, 0..96_000);
        assert_eq!(prepared.source_timing.origin, Time::ZERO);
        assert_eq!(prepared.source_timing.end, Time::from_millis(6000));
        assert_eq!(prepared.source_timing.output_frames, 96_000);
        assert!(prepared.source_timing.mono_stereo_only);
    }
    let (ctx, mut app, roles) = app_from_mux(&path);
    let before = Snapshot::of(&app);
    assert!(start(&mut app, &ctx));
    retire(&mut app, &ctx);
    assert_eq!(
        app.alignment_review.phase,
        Phase::Ready,
        "{:?}",
        app.alignment_review.error
    );
    let draft = app.alignment_review.draft.as_ref().unwrap();
    assert_eq!(draft.reports[0].estimate.lag_samples, 4800);
    assert_eq!(draft.reports[0].reference_origin, Time::ZERO);
    assert_eq!(draft.reports[0].target_origin, Time::ZERO);
    assert_eq!(draft.plan.deltas[0], Time::from_millis(-1300));
    assert_eq!(Snapshot::of(&app), before);
    assert!(apply(&mut app, &ctx));
    let mut expected = before.project.clone();
    let at = expected.timeline.find(roles.target).unwrap();
    expected.timeline.tracks[at.track].clips[at.index].start = Time::from_millis(700);
    assert_eq!(app.root_project(), &expected);
    for id in [roles.reference, roles.target] {
        assert_eq!(
            app.project().timeline.clip(id).unwrap().source,
            before.project.timeline.clip(id).unwrap().source
        );
    }
    assert_eq!(app.doc.editor.revision(), before.revision + 1);
    assert_eq!(app.state.selection, before.selection);
    assert_eq!(app.state.playhead, before.playhead);
    assert_eq!(app.settings, before.settings);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before.project);
    assert_eq!(app.doc.editor.undo_id(), before.undo);
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &expected);
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    assert_eq!(
        std::fs::metadata(&path).unwrap().modified().unwrap(),
        modified
    );
    fixture.unchanged();
    drop(app);
}

#[test]
fn explicit_admission_refuses_speed_long_crop_duplicate_and_cross_kind_metadata() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new(4800);
    let path = run_mux(&fixture);
    let (_, mut app, roles) = app_from_mux(&path);
    let original = app.root_project().clone();
    assert!(identity::eligible(&app, roles));
    for case in 0..4 {
        let mut project = original.clone();
        let at = project.timeline.find(roles.target).unwrap();
        let target = &mut project.timeline.tracks[at.track].clips[at.index];
        match case {
            0 => {
                target.speed = Speed::from_factor(2.0);
                target.source_len = None;
            }
            1 => {
                target.duration = Time::from_millis(60_001);
                target.source_len = None;
            }
            2 => {
                let duplicate = project.media[0].info.audio[0].clone();
                project.media[0].info.audio.push(duplicate);
            }
            3 => {
                let mut cross_kind = project.media[0].info.video[0].clone();
                cross_kind.index = 1;
                project.media[0].info.video.push(cross_kind);
            }
            _ => unreachable!(),
        }
        // Metadata controls deliberately do not claim native probing of invalid
        // metadata. Keep library metadata identical so a stale-entry guard cannot
        // masquerade as the intended source/clock admission refusal.
        app.doc = crate::document::Document::new(project, None);
        app.media.reset_for(app.doc.root_project());
        app.set_selection(vec![roles.reference, roles.target]);
        assign(&mut app, roles);
        let item = &app.project().media[0];
        let entry = app.media.get(item.id).unwrap();
        assert_eq!(entry.status, crate::media_library::EntryStatus::Ready);
        assert_eq!(entry.info.as_ref(), Some(&item.info));
        let before = Snapshot::of(&app);
        assert!(!identity::eligible(&app, roles), "case{case}");
        let error = identity::Stamp::capture(&app, roles, &app.alignment_review.selection_owner)
            .unwrap_err();
        assert_eq!(
            error,
            if case < 2 {
                identity::Error::Clock
            } else {
                identity::Error::Source
            }
        );
        assert_eq!(Snapshot::of(&app), before);
    }
    fixture.unchanged();
    drop(app);
}

#[test]
fn locked_focused_ancestor_refuses_an_otherwise_admissible_pair() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new(4800);
    let (_, mut app, roles) = fixture.app([1000, 2000]);
    let wrapper = app
        .edit("Group the test pair", |project| {
            project
                .timeline
                .group_clips(&[roles.reference, roles.target])
        })
        .unwrap();
    assert!(app.doc.editor.focus(vec![wrapper]));
    app.set_selection(vec![roles.reference, roles.target]);
    assign(&mut app, roles);
    assert!(
        identity::eligible(&app, roles),
        "unlocked focused pair is the control"
    );
    app.doc
        .editor
        .apply_root_edit("Lock focused ancestor", |project| {
            let at = project.timeline.find(wrapper).unwrap();
            project.timeline.tracks[at.track].locked = true;
            Ok(())
        })
        .unwrap();
    assert!(app.is_focused_scope_locked());
    let before = Snapshot::of(&app);
    assert!(!identity::eligible(&app, roles));
    assert!(matches!(
        identity::Stamp::capture(&app, roles, &app.alignment_review.selection_owner),
        Err(identity::Error::Locked)
    ));
    assert_eq!(Snapshot::of(&app), before);
    fixture.unchanged();
}
