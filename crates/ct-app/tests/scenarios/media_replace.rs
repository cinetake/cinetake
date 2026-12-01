use super::*;

fn four_stream_recording(reordered: bool) -> std::path::PathBuf {
    let mut args = vec![
        "-f",
        "lavfi",
        "-i",
        "color=red:s=64x36:r=10:d=2",
        "-f",
        "lavfi",
        "-i",
        "color=blue:s=64x36:r=10:d=2",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:sample_rate=48000:duration=2",
        "-f",
        "lavfi",
        "-i",
        "anullsrc=r=48000:cl=mono:d=2",
    ];
    let (name, maps, titles, length) = if reordered {
        (
            "clipboard-relinked.mkv",
            ["1:v", "0:v", "3:a", "2:a"],
            [
                "title=Webcam",
                "title=Screen",
                "title=System audio",
                "title=Microphone",
            ],
            "2",
        )
    } else {
        (
            "clipboard-original.mkv",
            ["0:v", "1:v", "2:a", "3:a"],
            [
                "title=Screen",
                "title=Webcam",
                "title=Microphone",
                "title=System audio",
            ],
            "1",
        )
    };
    for map in maps {
        args.extend(["-map", map]);
    }
    for (option, title) in [
        "-metadata:s:v:0",
        "-metadata:s:v:1",
        "-metadata:s:a:0",
        "-metadata:s:a:1",
    ]
    .into_iter()
    .zip(titles)
    {
        args.extend([option, title]);
    }
    args.extend(["-c:v", "ffv1", "-c:a", "pcm_s16le", "-t", length]);
    generate_fixture(name, &args)
}

fn assert_screen_and_microphone(project: &ct_model::Project) {
    let time = ct_model::Time::from_millis(200);
    let rgba = ct_engine::export::render_frame(project, time, [64, 36], None).unwrap();
    let center = (18 * 64 + 32) * 4;
    assert!(
        rgba[center] > 220 && rgba[center + 2] < 30,
        "expected the red screen"
    );
    let mut mixer =
        ct_engine::mixer::OfflineMixer::new(std::sync::Arc::new(project.clone()), 48_000);
    let mut pcm = [0.0f32; 4096];
    mixer.render(time, &mut pcm);
    assert!(
        pcm.iter().any(|sample| sample.abs() > 0.03),
        "expected the microphone tone"
    );
}

pub fn clipboard_relink() {
    use ct_model::{Clip, ClipSource, Time};

    let original = four_stream_recording(false);
    let replacement = four_stream_recording(true);
    let dir = tempfile::tempdir().unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    let (media, clip) = app(&mut h)
        .edit("Multistream recording", |p| {
            p.settings.canvas = [64, 36];
            let media = p.new_media_id();
            let info = ct_media::probe(&original).unwrap();
            let clip = Clip::new(
                Time::ZERO,
                Time::from_millis(750),
                ClipSource::Media {
                    media,
                    video_stream: Some(info.video[0].index),
                    audio_stream: Some(info.audio[0].index),
                },
                Time::ZERO,
                Some(info.duration),
            );
            p.media.push(ct_model::MediaItem {
                id: media,
                path: original.clone(),
                name: "original".into(),
                info,
                cursor: None,
                provenance: None,
            });
            Ok((media, p.timeline.insert_clip(0, clip)?))
        })
        .unwrap();
    assert_screen_and_microphone(app(&mut h).root_project());
    app(&mut h).set_selection(vec![clip]);
    app(&mut h).state.run(Action::Cut);
    h.run_idle();
    let ctx = h.ctx.clone();
    ct_app::media_replace::begin(&ctx, app(&mut h), media, replacement.clone());
    run_until(&mut h, |a| !a.state.media_replace.is_busy());
    h.get_by_label("Remove cursor data").click();
    h.run_idle();
    h.get_by_label("Apply replacement").click();
    run_until(&mut h, |a| !a.state.media_replace.is_open());
    app(&mut h).state.run(Action::RemoveUnusedMedia);
    h.run_idle();
    let before = app(&mut h).root_project().clone();
    assert!(before.media.is_empty());
    app(&mut h).state.run(Action::Paste);
    h.run_idle();
    let pasted = app(&mut h).root_project().clone();
    assert_eq!(pasted.media.len(), 1);
    assert_eq!(pasted.media[0].path, replacement);
    assert_eq!(
        pasted.timeline.tracks[0].clips[0].source_len,
        Some(pasted.media[0].info.duration)
    );
    assert_screen_and_microphone(&pasted);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before);
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &pasted);
    let path = dir.path().join("relinked.ctproj");
    app(&mut h).doc.save_as(&path).unwrap();
    let reopened = ct_model::Project::load(&path).unwrap();
    assert_eq!(reopened.media, pasted.media);
    assert_screen_and_microphone(&reopened);
}

pub fn mixed_drop() {
    #[derive(Debug)]
    struct Dropped(std::path::PathBuf);
    impl egui::DroppedFile for Dropped {
        fn path(&self) -> &std::path::Path {
            &self.0
        }
        fn bytes(&self) -> Result<Vec<u8>, String> {
            std::fs::read(&self.0).map_err(|e| e.to_string())
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let old = dir.path().join("old.ctproj");
    let target = dir.path().join("target.CTPROJ");
    let broken = dir.path().join("broken.ctproj");
    let picture = dir.path().join("companion.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([255, 0, 0, 255]))
        .save(&picture)
        .unwrap();
    std::fs::write(&broken, b"invalid project").unwrap();
    ct_model::Project::default().save(&target).unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    app(&mut h).doc.save_as(&old).unwrap();
    app(&mut h)
        .edit("Previous document", |p| {
            p.timeline.add_marker(ct_model::Time::ZERO, "Old edit");
            Ok(())
        })
        .unwrap();
    let before = app(&mut h).root_project().clone();
    let drop_batch = |h: &mut Harness<'static, Option<EditorApp>>, project: &std::path::Path| {
        for path in [picture.as_path(), project] {
            h.input_mut()
                .dropped_files
                .push(std::sync::Arc::new(Dropped(path.to_owned())));
        }
        h.run_idle();
        assert!(app(h).state.pending.is_some());
        assert!(app(h).media.entries().is_empty());
    };
    drop_batch(&mut h, &broken);
    h.get_by_label("Don’t Save").click();
    h.run_idle();
    assert!(app(&mut h).state.notice.as_ref().unwrap().is_error);
    assert_eq!(app(&mut h).root_project(), &before);
    assert!(app(&mut h).media.entries().is_empty());
    drop_batch(&mut h, &target);
    h.get_by_label("Cancel").click();
    h.run_idle();
    assert!(app(&mut h).state.pending.is_none());
    assert_eq!(app(&mut h).root_project(), &before);
    drop_batch(&mut h, &target);
    h.get_by_label("Save").click();
    run_until(&mut h, |a| {
        a.doc.path.as_ref() == Some(&target)
            && a.root_project().media.len() == 1
            && !a.media.is_busy()
    });
    assert_eq!(app(&mut h).root_project().media[0].path, picture);
    assert!(app(&mut h).root_project().timeline.markers.is_empty());
    assert_eq!(ct_model::Project::load(&old).unwrap(), before);
}

pub fn flow() {
    use ct_app::{media_replace, ui::groups};
    use ct_model::{Clip, ClipSource, Time};
    let old = generate_fixture(
        "replace-red.mkv",
        &[
            "-f",
            "lavfi",
            "-i",
            "color=red:s=160x90:r=10:d=3",
            "-c:v",
            "ffv1",
        ],
    );
    let new = generate_fixture(
        "replace-blue.mkv",
        &[
            "-f",
            "lavfi",
            "-i",
            "color=blue:s=160x90:r=10:d=3",
            "-c:v",
            "ffv1",
        ],
    );
    let short = generate_fixture(
        "replace-short.mkv",
        &[
            "-f",
            "lavfi",
            "-i",
            "color=green:s=160x90:r=10:d=0.2",
            "-c:v",
            "ffv1",
        ],
    );
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h).import_files(vec![old.clone()]);
    run_until(&mut h, |a| {
        !a.media.is_busy() && !a.root_project().media.is_empty()
    });
    let media = app(&mut h).root_project().media[0].id;
    let stream = app(&mut h).root_project().media[0].info.video[0].index;
    let (group, child) = app(&mut h)
        .edit("Replacement fixture", |p| {
            let mut clip = Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Media {
                    media,
                    video_stream: Some(stream),
                    audio_stream: None,
                },
                Time::from_seconds(0.5),
                Some(Time::from_seconds(3.0)),
            );
            clip.transform.scale.value = 0.8;
            clip.effects.shadow = Some(Default::default());
            let child = p.timeline.insert_clip(0, clip)?;
            let group = p.timeline.group_clips(&[child])?;
            Ok((group, child))
        })
        .unwrap();
    groups::open(app(&mut h), group);
    run_until(&mut h, |a| a.player.frame(child).is_some());
    let before = app(&mut h).root_project().clone();
    let red = app(&mut h).player.frame(child).unwrap();
    let ctx = h.ctx.clone();
    media_replace::begin(&ctx, app(&mut h), media, new.clone());
    run_until(&mut h, |a| !a.state.media_replace.is_busy());
    // Applying is gated on a deliberate sidecar choice even without cursor data.
    assert_eq!(app(&mut h).root_project(), &before);
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        screenshot(&mut h, &format!("phase10b-media-replace-{suffix}"));
    }
    app(&mut h).set_language(&ctx, Some(Language::English));
    h.run_idle();
    h.get_by_label("Remove cursor data").click();
    h.run_idle();
    h.get_by_label("Apply replacement").click();
    run_until(&mut h, |a| {
        !a.state.media_replace.is_open()
            && a.player
                .frame(child)
                .is_some_and(|frame| frame.rgba != red.rgba)
    });
    let after = app(&mut h).root_project().clone();
    assert_eq!(after.media[0].path, new);
    assert_eq!(app(&mut h).doc.editor.path(), [group]);
    assert_eq!(app(&mut h).media.get(media).unwrap().path, new);
    app(&mut h).open_preview(&ctx, media);
    assert!(app(&mut h).preview.is_some());
    app(&mut h).state.run(Action::Undo);
    run_until(&mut h, |a| {
        a.root_project() == &before
            && a.player
                .frame(child)
                .is_some_and(|frame| frame.rgba == red.rgba)
    });
    assert_eq!(app(&mut h).media.get(media).unwrap().path, old);
    assert!(
        app(&mut h).preview.is_none(),
        "undo discards a bin preview of the replaced file"
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &after);

    // A different path can change after probing while the confirmation is open.
    let scratch = tempfile::tempdir().unwrap();
    let candidate = scratch.path().join("stale-replacement.mkv");
    std::fs::copy(&new, &candidate).unwrap();
    let revision = app(&mut h).doc.editor.revision();
    let history = app(&mut h).doc.editor.undo_id();
    let generation = app(&mut h).media.get(media).unwrap().generation();
    media_replace::begin(&ctx, app(&mut h), media, candidate.clone());
    run_until(&mut h, |a| !a.state.media_replace.is_busy());
    h.get_by_label("Remove cursor data").click();
    h.run_idle();
    std::fs::write(&candidate, b"changed after the replacement probe").unwrap();
    h.get_by_label("Apply replacement").click();
    h.run_idle();
    assert!(!app(&mut h).state.media_replace.is_open());
    let notice = app(&mut h).state.notice.as_ref().unwrap();
    assert!(notice.is_error);
    assert_eq!(notice.text, ct_i18n::tr("replace-stale"));
    assert_eq!(app(&mut h).root_project(), &after);
    assert_eq!(app(&mut h).doc.editor.revision(), revision);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    assert_eq!(
        app(&mut h).media.get(media).unwrap().generation(),
        generation
    );

    media_replace::begin(&ctx, app(&mut h), media, short);
    run_until(&mut h, |a| !a.state.media_replace.is_busy());
    h.get_by_label("Keep the current cursor data").click();
    h.run_idle();
    h.get_by_label("Apply replacement").click();
    h.run_idle();
    h.get_by_label("The replacement is too short for the existing edits, frozen frames or masks.");
    assert_eq!(app(&mut h).root_project(), &after);
    h.get_by_label("Cancel").click();
    h.run_idle();

    // Missing nested sources are discoverable in the shared media bin and relink
    // through the same checked transaction without requiring a root-tab switch.
    app(&mut h).edit_root("Missing file fixture", |p| {
        p.media[0].path = "missing-source.mkv".into();
        Ok(())
    });
    h.run_idle();
    h.get_by_label("Locate file…");
    media_replace::begin(&ctx, app(&mut h), media, new.clone());
    run_until(&mut h, |a| !a.state.media_replace.is_busy());
    h.get_by_label("Remove cursor data").click();
    h.run_idle();
    h.get_by_label("Apply replacement").click();
    run_until(&mut h, |a| !a.state.media_replace.is_open());
    assert_eq!(app(&mut h).root_project().media[0].path, new);
}
