use super::*;
use ct_model::transcript::*;
use ct_model::{AudioStreamInfo, Editor, MediaId, MediaInfo, MediaItem, Speed};

fn ms(n: i64) -> Time {
    Time::from_millis(n)
}

fn clip_mut(project: &mut Project, id: ClipId) -> &mut Clip {
    let at = project.timeline.find(id).unwrap();
    &mut project.timeline.tracks[at.track].clips[at.index]
}

fn fixture() -> (Project, ClipId, SourceTranscript) {
    let stream = AudioStreamInfo {
        index: 3,
        sample_rate: 16_000,
        channels: 1,
        codec: "generated".into(),
        bit_rate: None,
        title: Some("Owned source".into()),
    };
    let record = SourceTranscript::new(
        TranscriptId::from_bytes([1; 16]).unwrap(),
        MediaId(7),
        stream.clone(),
        TranscriptAnalysis {
            word_points: None,
            fingerprint: FileFingerprint {
                bytes: 17,
                sha256: "a".repeat(64),
            },
            provenance: TranscriptProvenance {
                language: "en".into(),
                engine_revision: "b".repeat(40),
                helper_build: "c".repeat(64),
                model_sha256: "d".repeat(64),
                vad_sha256: "e".repeat(64),
                decoder_policy: "owned-v1".into(),
                recognition_policy: "owned-v1".into(),
            },
            timing: TranscriptTiming {
                rate: 16_000,
                precision: TranscriptTimingPrecision::Exact,
                source_origin: Time(7),
                source_frames: 320_000,
                retained_start: 0,
                retained_end: 320_000,
                requested_start: Time(7),
                requested_end: Time(14_112_000_007),
            },
            segments: vec![TranscriptSegmentData {
                start_sample: 0,
                end_sample: 320_000,
                original_text: "Original connected source".into(),
                reviewed_text: "Correction".into(),
            }],
        },
        vec![TranscriptSegmentId::from_bytes([2; 16]).unwrap()],
    )
    .unwrap();
    let mut project = Project::default();
    project.media.push(MediaItem {
        id: record.media,
        path: "owned-not-opened.wav".into(),
        name: "Owned fixture".into(),
        info: MediaInfo {
            duration: ms(20_000),
            container: "generated".into(),
            video: vec![],
            audio: vec![stream],
            file_size: 17,
            is_still_image: false,
        },
        cursor: None,
        provenance: None,
    });
    project.transcripts.upsert(record.clone(), false).unwrap();
    let id = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(8_000),
                ClipSource::Media {
                    media: record.media,
                    video_stream: None,
                    audio_stream: Some(3),
                },
                Time(7),
                Some(Time(14_112_000_007)),
            ),
        )
        .unwrap();
    (project, id, record)
}

fn color(project: &mut Project, track: usize, start: Time, duration: Time) -> ClipId {
    project
        .timeline
        .insert_clip(
            track,
            Clip::new(
                start,
                duration,
                ClipSource::Color([12, 34, 56, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap()
}

#[test]
fn explicit_cut_uses_model_ripple_and_one_fresh_editor_transaction() {
    let (mut project, id, record) = fixture();
    let later = color(&mut project, 1, ms(4_000), ms(1_000));
    project
        .timeline
        .captions
        .add(ms(500), ms(3_000), "Manual caption".into());
    project.timeline.markers.push(ct_model::Marker {
        id: ct_model::MarkerId(999),
        time: ms(4_000),
        label: "Chapter".into(),
    });
    project.timeline.camera = Some(ct_model::camera::CompositionCamera::default());
    let before = project.clone();
    let bytes = serde_json::to_vec(&project).unwrap();
    let cut = ms(1_000)..ms(2_000);
    let plan = prepare(&project, id, &record, cut.clone()).unwrap();
    assert_eq!(project, before);
    assert_eq!(serde_json::to_vec(&project).unwrap(), bytes);
    assert_eq!(plan.source_range, Time(705_600_007)..Time(1_411_200_007));
    assert_eq!((plan.affected_clips, plan.affected_tracks), (2, 2));
    assert_eq!(plan.after.clip(later).unwrap().start, ms(3_000));
    assert_eq!(plan.after.captions.cues[0].end, ms(2_000));
    assert_eq!(plan.after.markers[0].time, ms(3_000));
    assert_eq!(
        plan.audition_window(DEFAULT_CONTEXT).unwrap(),
        ms(750)..ms(2_250)
    );
    let mut editor = Editor::new(project);
    editor
        .apply("Reviewed range cut", |project| {
            let checked = prepare(project, id, &record, cut.clone()).unwrap();
            project
                .timeline
                .delete_range(checked.range.start, checked.range.end, None, true)
        })
        .unwrap();
    let edited = editor.project().clone();
    assert_eq!(edited.timeline, plan.after);
    assert_eq!(edited.transcripts, before.transcripts);
    assert_eq!(edited.media, before.media);
    assert!(editor.undo());
    assert_eq!(editor.project(), &before);
    assert!(!editor.can_undo());
    assert!(editor.redo());
    assert_eq!(editor.project(), &edited);
}

#[test]
fn nonzero_placement_trim_origin_and_two_times_speed_use_literal_floor_clock() {
    let (mut project, id, record) = fixture();
    let clip = clip_mut(&mut project, id);
    clip.start = ms(5_000);
    clip.source_in = Time(1_411_200_007);
    clip.speed = Speed::from_ppm(2_000_000);
    let cut = (ms(6_000) + Time(1))..(ms(7_000) + Time(3));
    let plan = prepare(&project, id, &record, cut.clone()).unwrap();
    assert_eq!(plan.range, cut);
    assert_eq!(plan.clip_bounds, ms(5_000)..ms(13_000));
    assert_eq!(plan.source_range, Time(2_822_400_009)..Time(4_233_600_013));
    let right = &plan.after.tracks[0].clips[1];
    assert_eq!(right.source_in, Time(4_233_600_013));
    assert_eq!(right.start, ms(6_000) + Time(1));
    assert_eq!(right.speed, Speed::from_ppm(2_000_000));
}

#[test]
fn source_binding_stale_record_and_unretained_cell_are_refused() {
    let (mut project, id, mut record) = fixture();
    let before = project.clone();
    project.media[0].info.audio[0].index = 0;
    assert_eq!(
        prepare(&project, id, &record, ms(1_000)..ms(2_000)),
        Err(Error::SourceMismatch)
    );
    project = before.clone();
    project.media[0].info.audio[0].title = None;
    assert_eq!(
        prepare(&project, id, &record, ms(1_000)..ms(2_000)),
        Err(Error::SourceMismatch)
    );
    project = before;
    record.edit_revision += 1;
    assert_eq!(
        prepare(&project, id, &record, ms(1_000)..ms(2_000)),
        Err(Error::InvalidRecord)
    );
    record.analysis.timing.requested_start = Time(8);
    record.analysis.timing.retained_start = 1;
    record.analysis.segments[0].end_sample = 319_999;
    project.transcripts = TranscriptStore::default();
    project.transcripts.upsert(record.clone(), false).unwrap();
    assert_eq!(
        prepare(&project, id, &record, Time::ZERO..ms(1_000)),
        Err(Error::OutsideAnalysis)
    );
    assert!(prepare(&project, id, &record, ms(1_000)..ms(2_000)).is_ok());
}

#[test]
fn locked_ripple_content_and_saved_partners_are_never_silently_skipped() {
    let (mut project, id, record) = fixture();
    let short = color(&mut project, 1, Time::ZERO, ms(500));
    project.timeline.tracks[1].locked = true;
    let cut = ms(1_000)..ms(2_000);
    assert!(prepare(&project, id, &record, cut.clone()).is_ok());
    for kind in 0..3 {
        let mut linked = project.clone();
        let first = clip_mut(&mut linked, id);
        match kind {
            0 => first.link = Some(ct_model::LinkId(800)),
            1 => first.sync_group = Some(ct_model::SyncGroupId(801)),
            _ => first.edit_link = Some(ct_model::EditLinkId(802)),
        }
        let partner = clip_mut(&mut linked, short);
        match kind {
            0 => partner.link = Some(ct_model::LinkId(800)),
            1 => partner.sync_group = Some(ct_model::SyncGroupId(801)),
            _ => partner.edit_link = Some(ct_model::EditLinkId(802)),
        }
        let before = linked.clone();
        assert_eq!(
            prepare(&linked, id, &record, cut.clone()),
            Err(Error::Locked)
        );
        assert_eq!(linked, before);
    }
    clip_mut(&mut project, short).start = ms(4_000);
    assert_eq!(prepare(&project, id, &record, cut), Err(Error::Locked));
}

#[test]
fn subminimum_outside_fragments_on_other_tracks_are_not_lost() {
    let (project, id, record) = fixture();
    let cut = ms(1_000)..ms(2_000);
    for (start, length) in [
        (ms(1_000) - Time(1), ms(2_000)),
        (Time::ZERO, ms(2_000) + Time(1)),
    ] {
        let mut other = project.clone();
        color(&mut other, 1, start, length);
        let before = other.clone();
        assert_eq!(
            prepare(&other, id, &record, cut.clone()),
            Err(Error::ShortFragment)
        );
        assert_eq!(other, before);
    }
    let mut exact = project;
    color(&mut exact, 1, ms(999), ms(1_002));
    let plan = prepare(&exact, id, &record, cut).unwrap();
    assert_eq!(plan.after.tracks[1].clips.len(), 2);
    assert!(
        plan.after.tracks[1]
            .clips
            .iter()
            .all(|clip| clip.duration == MIN_CLIP_DURATION)
    );
}

#[test]
fn invalid_ranges_extreme_intermediates_and_shifted_keys_refuse_atomically() {
    let (project, id, record) = fixture();
    for range in [
        Time::ZERO..Time(1),
        ms(2_000)..ms(1_000),
        Time(-1)..ms(1_000),
    ] {
        assert_eq!(
            prepare(&project, id, &record, range),
            Err(Error::InvalidRange)
        );
    }
    assert_eq!(
        prepare(&project, id, &record, ms(1_000)..ms(12_000)),
        Err(Error::RangeTooLong)
    );
    assert_eq!(
        prepare(&project, id, &record, ms(7_000)..ms(9_000)),
        Err(Error::OutsideClip)
    );
    for source_overflow in [false, true] {
        let mut extreme = project.clone();
        let clip = clip_mut(&mut extreme, id);
        if source_overflow {
            clip.duration = Time(i64::MAX);
            clip.source_in = Time(i64::MIN);
            clip.speed = Speed::from_ppm(2_000_000);
        } else {
            clip.start = Time(i64::MAX);
        }
        let before = extreme.clone();
        assert_eq!(
            prepare(&extreme, id, &record, ms(1_000)..ms(2_000)),
            Err(Error::TimeOverflow)
        );
        assert_eq!(extreme, before);
    }
    let mut animation = project.clone();
    clip_mut(&mut animation, id)
        .transform
        .opacity
        .keyframes
        .push(ct_model::Keyframe {
            time: Time(i64::MIN),
            value: 1.0,
            easing: ct_model::Easing::Linear,
        });
    assert_eq!(
        prepare(&animation, id, &record, ms(1_000)..ms(2_000)),
        Err(Error::TimeOverflow)
    );
    let plan = prepare(&project, id, &record, Time::ZERO..ms(1_000)).unwrap();
    assert_eq!(
        plan.audition_window(DEFAULT_CONTEXT).unwrap(),
        Time::ZERO..ms(1_250)
    );
    assert_eq!(plan.audition_window(Time(-1)), Err(Error::InvalidRange));
    assert_eq!(plan.audition_window(ms(1_001)), Err(Error::InvalidRange));
    let mut longer = project;
    clip_mut(&mut longer, id).duration = ms(12_000);
    let ten_seconds = prepare(&longer, id, &record, Time::ZERO..MAX_WINDOW).unwrap();
    assert_eq!(
        ten_seconds.audition_window(Time::ZERO).unwrap(),
        Time::ZERO..MAX_WINDOW
    );
    assert_eq!(
        ten_seconds.audition_window(DEFAULT_CONTEXT),
        Err(Error::RangeTooLong)
    );
}

#[test]
fn valid_magnetic_partners_follow_existing_delete_contract() {
    let (mut project, id, record) = fixture();
    let mut partner = project.timeline.clip(id).unwrap().clone();
    partner.id = ClipId(0);
    let other = project.timeline.insert_clip(1, partner).unwrap();
    project.timeline.set_magnetic(0, true).unwrap();
    let group = project.timeline.new_sync_group_id();
    for id in [id, other] {
        clip_mut(&mut project, id).sync_group = Some(group);
    }
    let plan = prepare(&project, id, &record, ms(1_000)..ms(2_000)).unwrap();
    assert_eq!(plan.affected_tracks, 2);
    for track in &plan.after.tracks[..2] {
        assert_eq!(track.clips.len(), 2);
        assert_eq!(track.clips[0].duration, ms(1_000));
        assert_eq!(track.clips[1].start, ms(1_000));
        assert_eq!(track.clips[1].source_in, Time(1_411_200_007));
    }
}
