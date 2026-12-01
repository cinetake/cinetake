use super::*;
use ct_model::{AudioStreamInfo, Editor, FrameRate, MarkerId, MediaInfo, Speed, Track};

fn s(value: f64) -> Time {
    Time::from_seconds(value)
}

fn audio(index: usize, title: &str) -> AudioStreamInfo {
    AudioStreamInfo {
        index,
        sample_rate: 48_000,
        channels: 2,
        codec: "pcm_f32le".into(),
        bit_rate: None,
        title: Some(title.into()),
    }
}

/// Media 1 is a screen recording with a microphone and the system audio; any other id
/// is a webcam file (picture only, as the recorder writes it).
fn media(id: u64, duration: f64, audio_streams: bool) -> MediaItem {
    MediaItem {
        id: MediaId(id),
        path: format!("recording-{id}.mkv").into(),
        name: format!("recording-{id}.mkv"),
        cursor: None,
        info: MediaInfo {
            duration: s(duration),
            container: "matroska".into(),
            file_size: 0,
            is_still_image: false,
            video: vec![VideoStreamInfo {
                index: 0,
                width: 640,
                height: 480,
                frame_rate: Some(FrameRate::FPS_30),
                codec: "ffv1".into(),
                pixel_format: "rgba".into(),
                rotation: 0,
                bit_rate: None,
                title: Some(
                    if id == 1 {
                        stream_title::SCREEN
                    } else {
                        stream_title::WEBCAM
                    }
                    .into(),
                ),
            }],
            audio: if audio_streams {
                vec![
                    audio(1, stream_title::MICROPHONE),
                    audio(2, stream_title::SYSTEM_AUDIO),
                ]
            } else {
                Vec::new()
            },
        },
        provenance: None,
    }
}

fn labels() -> RecordingLabels {
    RecordingLabels {
        screen: "Screen".into(),
        camera: "Camera".into(),
        microphone: "Microphone".into(),
        system_audio: "System audio".into(),
        audio: "Audio".into(),
    }
}

/// A screen recording with both sounds and a webcam file one frame longer.
fn fixture() -> (Project, RecordingLabels, Vec<ClipMarker>) {
    let mut project = Project::default();
    project.media = vec![media(1, 4.0, true), media(2, 4.0 + 1.0 / 30.0, false)];
    let markers = vec![ClipMarker {
        id: MarkerId(1),
        source_time: s(1.0),
        label: "Chapter".into(),
    }];
    (project, labels(), markers)
}

fn streams(clip: &Clip) -> (MediaId, Option<usize>, Option<usize>) {
    match clip.source {
        ClipSource::Media {
            media,
            video_stream,
            audio_stream,
        } => (media, video_stream, audio_stream),
        _ => panic!("media clip expected"),
    }
}

fn track_of(project: &Project, id: ClipId) -> &Track {
    &project.timeline.tracks[project.timeline.find(id).unwrap().track]
}

#[test]
fn a_longer_separate_camera_past_the_timeline_limit_rolls_back_every_part() {
    let (mut project, labels, markers) = fixture();
    let len = project.media[0].info.duration;
    let last = Clip::new(
        Time::MAX - len - s(1.0),
        s(1.0),
        ClipSource::Color([0; 4]),
        Time::ZERO,
        None,
    );
    project.timeline.insert_clip(0, last).unwrap();
    let before = project.clone();
    assert!(matches!(
        place(
            &mut project,
            MediaId(1),
            Some(MediaId(2)),
            &markers,
            &labels
        ),
        Err(EditError::InvalidTime)
    ));
    assert_eq!(project, before);
}

#[test]
fn muxed_recording_roles_survive_reordered_and_recapitalized_titles() {
    let mut project = Project::default();
    let mut item = media(1, 2.0, true);
    item.info.video[0].title = Some(" screen ".into());
    let mut camera = item.info.video[0].clone();
    camera.title = Some("WEBCAM".into());
    camera.index = 7;
    item.info.video.insert(0, camera);
    item.info.audio[0].title = Some(" microphone ".into());
    item.info.audio[1].title = Some("SYSTEM AUDIO".into());
    project.media.push(item);
    let labels = labels();
    let placed = place(&mut project, MediaId(1), None, &[], &labels).unwrap();
    let [screen, mic, system, camera] = placed.clips[..] else {
        panic!("expected four streams")
    };
    assert_eq!(streams(project.timeline.clip(screen).unwrap()).1, Some(0));
    assert_eq!(streams(project.timeline.clip(camera).unwrap()).1, Some(7));
    assert_eq!(
        track_of(&project, mic).name.as_deref(),
        Some(labels.microphone.as_str())
    );
    assert_eq!(
        track_of(&project, system).name.as_deref(),
        Some(labels.system_audio.as_str())
    );
}

#[test]
fn every_recorded_stream_is_placed_once_with_separate_roles_and_one_undo() {
    let (project, labels, markers) = fixture();
    let mut editor = Editor::new(project.clone());
    let result = editor
        .apply("Add recording", |p| {
            place(p, MediaId(1), Some(MediaId(2)), &markers, &labels)
        })
        .unwrap();
    let placed = editor.project();
    let timeline = &placed.timeline;
    let [screen, microphone, system, camera] = result.clips[..] else {
        panic!("four parts: {:?}", result.clips);
    };
    assert_eq!((result.screen, result.camera), (screen, Some(camera)));
    let clip = |id| timeline.clip(id).unwrap();
    assert_eq!(streams(clip(screen)), (MediaId(1), Some(0), None));
    assert_eq!(streams(clip(microphone)), (MediaId(1), None, Some(1)));
    assert_eq!(streams(clip(system)), (MediaId(1), None, Some(2)));
    assert_eq!(streams(clip(camera)), (MediaId(2), Some(0), None));
    assert_eq!(clip(camera).duration, s(4.0 + 1.0 / 30.0));
    assert_eq!(clip(screen).markers, markers);
    // Each source on its own track, bottom to top in file order, the webcam on top;
    // the default project's blank tracks and the created ones carry the part names.
    // The clips keep showing their file names, which tell recordings apart and follow
    // no UI language.
    let tracks: Vec<_> = result
        .clips
        .iter()
        .map(|id| timeline.find(*id).unwrap().track)
        .collect();
    assert_eq!(tracks, [0, 1, 2, 3]);
    for (id, name) in [
        (screen, "Screen"),
        (microphone, "Microphone"),
        (system, "System audio"),
        (camera, "Camera"),
    ] {
        assert_eq!(clip(id).name, None);
        assert_eq!(track_of(placed, id).name.as_deref(), Some(name));
    }
    let first = clip(screen);
    assert!(first.link.is_some());
    assert!(first.sync_group.is_some());
    for id in &result.clips {
        let part = clip(*id);
        assert_eq!(part.start, result.start);
        assert_eq!((part.source_in, part.speed), (Time::ZERO, Speed::NORMAL));
        assert_eq!(part.link, first.link, "one source clock");
        assert_eq!(part.sync_group, first.sync_group, "one recording");
        assert_eq!(
            part.edit_link, None,
            "each part stays selectable on its own"
        );
        if *id != screen {
            assert!(part.markers.is_empty(), "chapter points only once");
        }
    }
    assert_eq!(timeline.resolved_markers().len(), 1);
    let placed = placed.clone();
    assert!(editor.undo());
    assert_eq!(editor.project(), &project);
    assert!(!editor.can_undo());
    assert!(editor.redo());
    assert_eq!(editor.project(), &placed);
}

#[test]
fn packed_screen_origin_neutral_audio_tracks_and_existing_names_are_preserved() {
    let (mut project, labels, markers) = fixture();
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                s(2.0),
                ClipSource::Color([0; 4]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project
        .timeline
        .insert_clip(
            1,
            Clip::new(
                Time::ZERO,
                s(8.0),
                ClipSource::Color([0; 4]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project.timeline.tracks[1].name = Some("Existing title".into());
    project.timeline.tracks[1].volume = 0.3;
    project.timeline.tracks[1].muted = true;
    project.timeline.set_magnetic(0, true).unwrap();
    let result = place(
        &mut project,
        MediaId(1),
        Some(MediaId(2)),
        &markers,
        &labels,
    )
    .unwrap();
    assert_eq!(
        result.start,
        s(2.0),
        "the packed screen starts before timeline end"
    );
    assert!(
        project
            .timeline
            .tracks
            .iter()
            .any(|t| t.name.as_deref() == Some("Existing title") && t.muted && t.volume == 0.3)
    );
    assert_eq!(
        project.timeline.tracks[0].name, None,
        "a track with content keeps its name"
    );
    for id in result.clips {
        let at = project.timeline.find(id).unwrap();
        let track = &project.timeline.tracks[at.track];
        let clip = &track.clips[at.index];
        assert_eq!(clip.start, s(2.0));
        if clip.source.has_audio() {
            assert!(crate::recording_layout::plays_voice_as_recorded(track));
            assert!(!track.hidden);
        }
    }
    assert_eq!(project.timeline.resolved_markers()[0].time, s(3.0));
}

#[test]
fn every_part_retimes_the_whole_recording_through_its_source_clock() {
    let (mut project, labels, markers) = fixture();
    let result = place(
        &mut project,
        MediaId(1),
        Some(MediaId(2)),
        &markers,
        &labels,
    )
    .unwrap();
    for id in &result.clips {
        // Selecting one part selects only it, so its single-clip tools stay available.
        assert_eq!(project.timeline.edit_linked_ids(&[*id]), [*id]);
        let mut partners = project.timeline.linked_partners(&[*id]);
        partners.push(*id);
        partners.sort();
        let mut all = result.clips.clone();
        all.sort();
        assert_eq!(partners, all, "{id:?} plays in sync with every other part");
    }
    // Speed commands retime the selection with its partners (as the editor does).
    let microphone = result.clips[1];
    let group = crate::ui::speed::with_partners(&project.timeline, &[microphone]);
    project
        .timeline
        .set_speed(&group, Speed::from_factor(2.0), None)
        .unwrap();
    let screen = project.timeline.clip(result.screen).unwrap().clone();
    assert_eq!(screen.speed, Speed::from_factor(2.0));
    for id in &result.clips {
        let clip = project.timeline.clip(*id).unwrap();
        assert_eq!(
            (clip.start, clip.source_in, clip.speed),
            (screen.start, screen.source_in, screen.speed),
            "{id:?}"
        );
    }
    assert_eq!(project.timeline.resolved_markers()[0].time, s(0.5));
    // Unlink takes a part out of the shared clock; the others stay in sync.
    project.timeline.unlink_clips(&[microphone]).unwrap();
    assert!(project.timeline.linked_partners(&[microphone]).is_empty());
    assert_eq!(project.timeline.linked_partners(&[result.screen]).len(), 2);
    project.timeline.validate().unwrap();
}

#[test]
fn linked_by_the_user_the_parts_move_split_and_trim_together() {
    let (mut project, labels, markers) = fixture();
    let result = place(
        &mut project,
        MediaId(1),
        Some(MediaId(2)),
        &markers,
        &labels,
    )
    .unwrap();
    project.timeline.link_clips(&result.clips).unwrap();
    project
        .timeline
        .move_clips(&[result.screen], s(2.0), 0)
        .unwrap();
    assert!(
        result
            .clips
            .iter()
            .all(|id| project.timeline.clip(*id).unwrap().start == s(2.0))
    );
    let right = project.timeline.split(&[result.screen], s(3.0)).unwrap();
    assert_eq!(right.len(), 4);
    assert_eq!(project.timeline.resolved_markers().len(), 1);
    assert_eq!(project.timeline.resolved_markers()[0].time, s(3.0));
    // Trimming the end of one part trims every part by the same amount.
    let ends = |project: &Project| -> Vec<Time> {
        right
            .iter()
            .map(|id| project.timeline.clip(*id).unwrap().end())
            .collect()
    };
    let before = ends(&project);
    project.timeline.trim_end(right[1], s(5.5)).unwrap();
    for (before, after) in before.into_iter().zip(ends(&project)) {
        assert_eq!(before - after, s(0.5));
    }
    project.timeline.delete_clips(&[result.screen]).unwrap();
    assert_eq!(project.timeline.all_clip_ids().len(), 4);
    project.timeline.unlink_clips(&[right[0]]).unwrap();
    project.timeline.move_clips(&[right[0]], s(1.0), 0).unwrap();
    assert!(
        right[1..]
            .iter()
            .all(|id| project.timeline.clip(*id).unwrap().start == s(3.0))
    );
    project.timeline.validate().unwrap();
}

#[test]
fn placement_failure_is_atomic_and_unknown_audio_is_not_silently_dropped() {
    let (mut project, labels, markers) = fixture();
    project.timeline.tracks[0].locked = true;
    let before = project.clone();
    assert_eq!(
        place(&mut project, MediaId(1), None, &markers, &labels),
        Err(EditError::Locked)
    );
    assert_eq!(project, before);
    project.timeline.tracks[0].locked = false;
    let extra = AudioStreamInfo {
        index: 3,
        title: Some("Additional channel".into()),
        ..project.media[0].info.audio[0].clone()
    };
    // Listed twice by a damaged probe: still one part.
    project.media[0].info.audio.push(extra.clone());
    project.media[0].info.audio.push(extra);
    let untitled = AudioStreamInfo {
        index: 4,
        title: None,
        ..project.media[0].info.audio[0].clone()
    };
    project.media[0].info.audio.push(untitled);
    let result = place(&mut project, MediaId(1), None, &markers, &labels).unwrap();
    assert_eq!(
        result.clips.len(),
        5,
        "four unique audio streams and the screen"
    );
    let names: Vec<_> = result.clips[3..]
        .iter()
        .map(|id| {
            let clip = project.timeline.clip(*id).unwrap();
            (
                streams(clip).2,
                track_of(&project, *id).name.clone().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        names,
        [
            (Some(3), "Additional channel".to_owned()),
            (Some(4), "Audio".to_owned())
        ]
    );
    let mut tracks: Vec<_> = result
        .clips
        .iter()
        .map(|id| project.timeline.find(*id).unwrap().track)
        .collect();
    tracks.dedup();
    assert_eq!(tracks.len(), 5, "one track each");
}

#[test]
fn a_recording_of_one_part_forms_no_group() {
    let (mut project, labels, _) = fixture();
    project.media[0] = media(1, 4.0, false);
    let result = place(&mut project, MediaId(1), None, &[], &labels).unwrap();
    assert_eq!(result.clips, [result.screen]);
    let screen = project.timeline.clip(result.screen).unwrap();
    assert!(screen.link.is_some());
    assert_eq!(screen.sync_group, None);
}

#[test]
fn recordings_without_a_picture_change_nothing() {
    let (mut project, labels, markers) = fixture();
    project.media[0].info.video.clear();
    let before = project.clone();
    assert_eq!(
        place(&mut project, MediaId(1), None, &markers, &labels),
        Err(EditError::NotFound)
    );
    assert_eq!(project, before);
    assert_eq!(
        place(&mut project, MediaId(9), None, &markers, &labels),
        Err(EditError::NotFound)
    );
    assert_eq!(project, before);
}

/// The lengths of the parts (seconds) and the media length each may play.
fn lengths(project: &Project, ids: &[ClipId]) -> Vec<(f64, Option<Time>)> {
    ids.iter()
        .map(|id| {
            let clip = project.timeline.clip(*id).unwrap();
            (clip.duration.as_seconds(), clip.source_len)
        })
        .collect()
}

#[test]
fn files_without_a_stored_length_never_keep_the_recording_off_the_timeline() {
    // A webcam file whose encoder stopped without writing its length: the recording is
    // placed with it, in sync, as long as the screen recording.
    let (mut project, labels, markers) = fixture();
    project.media[1].info.duration = Time::ZERO;
    let result = place(
        &mut project,
        MediaId(1),
        Some(MediaId(2)),
        &markers,
        &labels,
    )
    .unwrap();
    assert_eq!(result.clips.len(), 4);
    assert_eq!(result.unknown_length, [MediaId(2)], "for a notice");
    assert_eq!(lengths(&project, &result.clips), [(4.0, Some(s(4.0))); 4]);
    let mut partners = project.timeline.linked_partners(&[result.screen]);
    partners.push(result.screen);
    partners.sort();
    let mut all = result.clips.clone();
    all.sort();
    assert_eq!(partners, all, "one source clock");
    // A screen recording without one takes the webcam's length.
    let (mut project, labels, markers) = fixture();
    project.media[0].info.duration = Time::ZERO;
    let result = place(
        &mut project,
        MediaId(1),
        Some(MediaId(2)),
        &markers,
        &labels,
    )
    .unwrap();
    assert_eq!(result.unknown_length, [MediaId(1)]);
    let webcam = s(4.0 + 1.0 / 30.0);
    assert_eq!(
        lengths(&project, &result.clips),
        [(webcam.as_seconds(), Some(webcam)); 4]
    );
    // Neither has one: the default length, with the media's end left open, as for any
    // file without a length.
    let (mut project, labels, markers) = fixture();
    project.media[0].info.duration = Time::ZERO;
    project.media[1].info.duration = Time::ZERO;
    let result = place(
        &mut project,
        MediaId(1),
        Some(MediaId(2)),
        &markers,
        &labels,
    )
    .unwrap();
    let default = ct_model::timeline::DEFAULT_STILL_DURATION;
    assert_eq!(
        lengths(&project, &result.clips),
        [(default.as_seconds(), None); 4]
    );
    assert_eq!(result.unknown_length, [MediaId(1), MediaId(2)]);
    project.timeline.validate().unwrap();
}

#[test]
fn following_the_unknown_length_notice_shortens_that_file_alone() {
    // The webcam file has no stored length, so its part took the screen's 4 s. As the
    // notice (`recording-length-unknown-part`) says, the tracks of the other parts are
    // locked while its end is dragged to where the file really ends.
    let (mut project, labels, markers) = fixture();
    project.media[1].info.duration = Time::ZERO;
    let result = place(
        &mut project,
        MediaId(1),
        Some(MediaId(2)),
        &markers,
        &labels,
    )
    .unwrap();
    let camera = result.camera.unwrap();
    let timeline = &mut project.timeline;
    let others: Vec<usize> = result.clips[..3]
        .iter()
        .map(|id| timeline.find(*id).unwrap().track)
        .collect();
    for track in &others {
        timeline.tracks[*track].locked = true;
    }
    timeline
        .extend_edge(camera, ct_model::Edge::End, s(3.0), FrameRate::FPS_30)
        .unwrap();
    for track in &others {
        timeline.tracks[*track].locked = false;
    }
    let ends: Vec<f64> = result
        .clips
        .iter()
        .map(|id| timeline.clip(*id).unwrap().end().as_seconds())
        .collect();
    assert_eq!(ends, [4.0, 4.0, 4.0, 3.0]);
    // It still belongs to the recording.
    let mut group = timeline.edit_group_ids(&[result.screen]);
    group.sort();
    let mut all = result.clips.clone();
    all.sort();
    assert_eq!(group, all);
    assert!(timeline.linked_partners(&[result.screen]).contains(&camera));
}

#[test]
fn a_cut_screen_retimes_each_half_with_its_own_parts() {
    let (mut project, labels, markers) = fixture();
    let result = place(
        &mut project,
        MediaId(1),
        Some(MediaId(2)),
        &markers,
        &labels,
    )
    .unwrap();
    // The usual way: the screen picture alone selected and cut at 2 s.
    project.timeline.split(&[result.screen], s(2.0)).unwrap();
    let speed_up = |project: &mut Project, id: ClipId, factor: f64| {
        let group = crate::ui::speed::with_partners(&project.timeline, &[id]);
        project
            .timeline
            .set_speed(&group, Speed::from_factor(factor), None)
            .unwrap();
    };
    speed_up(&mut project, result.screen, 1.25);
    let right = project.timeline.tracks[0].clips[1].id;
    speed_up(&mut project, right, 2.0);
    // At any moment every part plays the media time the screen picture shows.
    let timeline = &project.timeline;
    for t in [0.5, 1.5, 2.0, 2.5] {
        let at = s(t);
        let picture = timeline.tracks[0].clip_at(at).unwrap().source_time(at);
        let parts: Vec<_> = timeline.tracks[1..]
            .iter()
            .filter_map(|track| track.clip_at(at))
            .collect();
        assert_eq!(parts.len(), 3, "{t} s");
        for part in parts {
            assert_eq!(part.source_time(at), picture, "{t} s, {:?}", part.source);
        }
    }
}

#[test]
fn a_webcam_file_keeps_its_rotation_and_any_sound_of_its_own() {
    let (mut project, labels, markers) = fixture();
    let camera = &mut project.media[1].info;
    camera.video[0].rotation = 90;
    camera.audio.push(audio(1, "Camera microphone"));
    let result = place(
        &mut project,
        MediaId(1),
        Some(MediaId(2)),
        &markers,
        &labels,
    )
    .unwrap();
    let [screen, _, _, camera, camera_sound] = result.clips[..] else {
        panic!("five parts: {:?}", result.clips);
    };
    let timeline = &project.timeline;
    assert_eq!(
        timeline.clip(camera).unwrap().transform,
        picture_in_picture([480, 640], project.settings.canvas),
        "the displayed (portrait) size"
    );
    let sound = timeline.clip(camera_sound).unwrap();
    assert_eq!(streams(sound), (MediaId(2), None, Some(1)));
    assert_eq!(
        track_of(&project, camera_sound).name.as_deref(),
        Some("Camera microphone")
    );
    let screen = timeline.clip(screen).unwrap();
    assert_eq!(
        (sound.start, sound.source_in, sound.link),
        (screen.start, screen.source_in, screen.link)
    );
    assert!(timeline.find(camera_sound).unwrap().track > timeline.find(camera).unwrap().track);
}

#[test]
fn placed_recordings_need_version_9() {
    // From version 9 on, the saved sync group says which parts are one recording.
    let (mut project, labels, markers) = fixture();
    let result = place(&mut project, MediaId(1), Some(MediaId(2)), &[], &labels).unwrap();
    assert_eq!(result.clips.len(), 4);
    assert_eq!(project.required_version(), 9, "without markers");
    let (mut project, ..) = fixture();
    place(&mut project, MediaId(1), None, &markers, &labels).unwrap();
    assert_eq!(project.required_version(), 9, "with clip markers");
}

/// Whether the clips `ids` start together at the same media time and speed.
fn play_in_sync(timeline: &Timeline, ids: &[ClipId]) -> bool {
    let clock = |id: &ClipId| {
        let clip = timeline.clip(*id).unwrap();
        (clip.start, clip.source_in, clip.speed)
    };
    ids.iter().all(|id| clock(id) == clock(&ids[0]))
}

#[test]
fn placed_recordings_on_a_magnetic_track_are_deleted_reordered_and_held_as_wholes() {
    // Three recordings with webcams a frame longer on a magnetic lowest track: the
    // webcams of neighbours overlap by that frame, so placement alternates them between
    // two camera tracks.
    let mut project = Project::default();
    for n in 0..3 {
        let screen = media(1, 4.0, true);
        let webcam = media(2, 4.0 + 1.0 / 30.0, false);
        project.media.push(MediaItem {
            id: MediaId(10 + n),
            ..screen
        });
        project.media.push(MediaItem {
            id: MediaId(20 + n),
            ..webcam
        });
    }
    project.timeline.set_magnetic(0, true).unwrap();
    let placed: Vec<PlacedRecording> = (0..3)
        .map(|n| {
            let (screen, webcam) = (MediaId(10 + n), Some(MediaId(20 + n)));
            place(&mut project, screen, webcam, &[], &labels()).unwrap()
        })
        .collect();
    let camera_tracks: Vec<usize> = placed
        .iter()
        .map(|p| project.timeline.find(p.camera.unwrap()).unwrap().track)
        .collect();
    assert_eq!(camera_tracks, [3, 4, 3]);
    let timeline = &project.timeline;
    let all_in_sync = |timeline: &Timeline| {
        placed
            .iter()
            .filter(|p| timeline.clip(p.screen).is_some())
            .all(|p| play_in_sync(timeline, &p.clips))
    };
    // Each one deleted by a sound or ripple deleted by its screen.
    for (n, recording) in placed.iter().enumerate() {
        let mut deleted = timeline.clone();
        let removed = deleted.delete_clips(&[recording.clips[1]]).map(|r| r.len());
        assert_eq!(removed, Ok(4), "recording {n}");
        assert!(all_in_sync(&deleted), "recording {n}");
        let mut rippled = timeline.clone();
        let removed = rippled
            .ripple_delete_clips(&[recording.screen])
            .map(|r| r.len());
        assert_eq!(removed, Ok(4), "recording {n}");
        assert!(all_in_sync(&rippled), "recording {n}");
        rippled.validate().unwrap();
    }
    // Dragged before or after another one.
    let drags = [(1, -4.0), (2, -4.0), (0, 4.5), (2, -8.0), (0, 10.5)];
    for (n, delta) in drags {
        let mut moved = timeline.clone();
        let result = moved.move_clips(&[placed[n].screen], s(delta), 0);
        assert_eq!(result, Ok(()), "recording {n} by {delta}");
        assert!(all_in_sync(&moved), "recording {n} by {delta}");
        moved.validate().unwrap();
    }
    // The last frame of both pictures of the first one held: the second one waits.
    let mut held = timeline.clone();
    let pictures = [placed[0].screen, placed[0].camera.unwrap()];
    held.hold_frames(&pictures, ct_model::Edge::End, s(0.5), FrameRate::FPS_30)
        .unwrap();
    assert!(all_in_sync(&held));
    held.validate().unwrap();
}

mod drawings;
