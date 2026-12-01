//! Pure stored-metadata admission and fresh-clip insertion, not import/Ready proof.
use super::*;

fn prepared(
    app: &EditorApp,
    source: &MediaItem,
    track: TrackId,
    at: Time,
    chosen: Option<usize>,
) -> PreparedPlacement {
    let mut incoming = EditorApp::clip_for_media(source, at);
    if let Some(index) = chosen {
        let ClipSource::Media { audio_stream, .. } = &mut incoming.source else {
            panic!("ordinary media")
        };
        *audio_stream = Some(index);
    }
    PreparedPlacement {
        stamp: Stamp::capture(app),
        media: source.clone(),
        generation: 0,
        track,
        incoming,
        audio_override: chosen,
    }
}

#[test]
fn explicit_placement_audio_is_global_mono_or_stereo_exact_and_never_rewrites_old_content() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let mut source = item();
    // Unrelated GLOBAL video9, first audio3 (six channels), chosen second audio17
    // (mono). Neither ordinal0/1 nor the video index is an audio choice.
    source.info.audio[0].channels = 6;
    let mut mono = source.info.audio[0].clone();
    mono.index = 17;
    mono.channels = 1;
    source.info.audio.push(mono);
    let mut project = ct_model::Project::default();
    project.media.push(source.clone());
    let track = project.timeline.tracks[1].id;
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(1000),
                ClipSource::Color([13, 31, 53, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let cue = project.timeline.captions.add(
        Time::from_millis(100),
        Time::from_millis(800),
        "Retained manual caption".into(),
    );
    let caption = project.timeline.captions.cue_mut(cue).unwrap();
    caption.fade = Some(ct_model::captions::CaptionFade::preset(
        caption.end - caption.start,
    ));
    caption.typewriter = Some(ct_model::captions::CaptionTypewriter::preset(
        caption.end - caption.start,
    ));
    app.doc = Document::new(project, None);
    let at = Time::from_millis(1000) + Time(7);
    assert!(
        ordinary(&source).is_err(),
        "default still refuses unsupported first audio layout"
    );
    assert_eq!(
        ordinary_with_audio(&source, Some(17)).unwrap(),
        Time::from_millis(700000),
        "no recognition source-duration cap"
    );
    for bad in [0, 1, 9, 3, usize::MAX] {
        assert!(
            ordinary_with_audio(&source, Some(bad)).is_err(),
            "invalid or unsupported global choice{bad}"
        );
    }
    for reason in 0..6 {
        let mut bad = source.clone();
        match reason {
            0 => bad.info.audio[1].index = bad.info.video[0].index,
            1 => bad.info.audio[1].index = bad.info.audio[0].index,
            2 => bad.info.audio[0].sample_rate = 0,
            3 => bad.info.audio[1].channels = 0,
            4 => bad.info.audio[0].title = Some(ct_model::media::stream_title::MICROPHONE.into()),
            _ => bad.cursor = Some("declared-not-opened-cursor-log".into()),
        }
        assert!(
            ordinary_with_audio(&bad, Some(17)).is_err(),
            "metadata reason{reason}"
        );
    }
    let mut still = source.clone();
    still.info.is_still_image = true;
    still.info.audio.clear();
    assert!(ordinary_with_audio(&still, Some(17)).is_err());
    assert_eq!(ordinary(&still).unwrap(), DEFAULT_STILL_DURATION);
    // A valid explicit audio-only source also retains its GLOBAL choice.
    let mut audio_only = source.clone();
    audio_only.info.video.clear();
    assert_eq!(
        ordinary_with_audio(&audio_only, Some(17)).unwrap(),
        source.info.duration
    );
    let mut default_source = source.clone();
    default_source.info.audio[0].channels = 2;
    assert_eq!(
        ordinary(&default_source).unwrap(),
        ordinary_with_audio(&default_source, None).unwrap()
    );
    let baseline = EditorApp::clip_for_media(&default_source, at);
    assert!(binding_matches(&default_source, &baseline, None));
    assert_eq!(
        baseline.source,
        ClipSource::Media {
            media: source.id,
            video_stream: Some(9),
            audio_stream: Some(3)
        }
    );
    let original = app.root_project().clone();
    assert!(
        PreparedPlacement::prepare_with_audio(&app, &source, track, at, 17).is_err(),
        "saved metadata alone cannot acquire Ready or import authority"
    );
    let explicit = prepared(&app, &source, track, at, Some(17));
    assert!(
        !explicit.current(&app),
        "this pure fixture has no Ready cache authority"
    );
    assert!(binding_matches(&source, &explicit.incoming, Some(17)));
    assert!(
        !binding_matches(&source, &explicit.incoming, None),
        "a chosen override is not reinterpreted as default first audio"
    );
    assert!(
        !binding_matches(&source, &explicit.incoming, Some(3)),
        "a different captured choice cannot authorize the incoming clip"
    );
    let mut altered = prepared(&app, &source, track, at, Some(17));
    altered.audio_override = Some(3);
    assert!(!altered.current(&app));
    let mut rejected = original.clone();
    assert!(altered.insert(&mut rejected).is_err());
    assert_eq!(rejected, original);
    let mut inserted = original.clone();
    let id = explicit.insert(&mut inserted).unwrap();
    let mut expected_clip = EditorApp::clip_for_media(&source, at);
    let ClipSource::Media { audio_stream, .. } = &mut expected_clip.source else {
        panic!("ordinary media")
    };
    *audio_stream = Some(17);
    expected_clip.id = id;
    assert_eq!(inserted.timeline.clip(id), Some(&expected_clip));
    assert_eq!(inserted.timeline.tracks[0], original.timeline.tracks[0]);
    assert_eq!(inserted.timeline.tracks[1].clips, vec![expected_clip]);
    assert_eq!(inserted.timeline.captions, original.timeline.captions);
    assert_eq!(inserted.timeline.markers, original.timeline.markers);
    assert_eq!(inserted.timeline.camera, original.timeline.camera);
    assert_eq!(inserted.media, original.media);
    assert_eq!(app.root_project(), &original);
    let mut changed = original.clone();
    changed.media[0].info.audio[1].index = 18;
    let before = changed.clone();
    assert!(explicit.insert(&mut changed).is_err());
    assert_eq!(
        changed, before,
        "changed chosen descriptor refuses atomically"
    );
}
