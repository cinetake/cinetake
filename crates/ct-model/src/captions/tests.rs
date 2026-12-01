use super::*;
use crate::{Clip, ClipSource, Project, Speed, Timeline};

#[test]
fn reference_srt_bom_crlf_missing_numbers_and_multiline() {
    let source = "\u{feff}7\r\n00:00:01,250 --> 00:00:03,400\r\nHello <i>world</i>\r\nПривет\r\n\r\n00:00:04.000 --> 00:00:05.010 position:20%\r\nSecond\r\n";
    let track = CaptionTrack::parse(source, CaptionFormat::Srt).unwrap();
    assert_eq!(track.cues.len(), 2);
    assert_eq!(track.cues[0].start, Time::from_millis(1250));
    assert_eq!(track.cues[0].end, Time::from_millis(3400));
    assert_eq!(track.cues[0].text, "Hello <i>world</i>\nПривет");
    assert_eq!(track.cues[1].settings, "position:20%");
    assert_eq!(track.export(CaptionFormat::Srt), source);
}

#[test]
fn reference_vtt_keeps_ids_settings_comments_styles_and_header() {
    let source = "\u{feff}WEBVTT Example\r\nLanguage: de\r\n\r\nSTYLE\r\n::cue { color: lime; }\r\n\r\nNOTE hello\r\ncomment\r\n\r\nintro\r\n00:01.000 --> 00:02.500 align:start line:90%\r\n<v Anna>Hallo &amp; привет\r\n\r\n00:03.000 --> 00:04.000\r\nNext";
    let mut track = CaptionTrack::parse(source, CaptionFormat::WebVtt).unwrap();
    assert_eq!(track.cues[0].identifier.as_deref(), Some("intro"));
    assert_eq!(track.cues[0].settings, "align:start line:90%");
    assert_eq!(track.export(CaptionFormat::WebVtt), source);
    track.cues[0].text = "Edited".into();
    let edited = track.export(CaptionFormat::WebVtt);
    assert!(edited.contains("STYLE\n::cue { color: lime; }"));
    assert!(edited.contains("NOTE hello\ncomment"));
    let reparsed = CaptionTrack::parse(&edited, CaptionFormat::WebVtt).unwrap();
    assert_eq!(reparsed.cues[0].text, "Edited");
    assert_eq!(reparsed.cues[0].settings, track.cues[0].settings);
}

#[test]
fn invalid_times_are_rejected_without_panics() {
    for source in [
        "00:00:04,000 --> 00:00:03,000\na",
        "00:99:00,000 --> 01:40:00,000\na",
        "00:00:00,000 --> tomorrow\na",
    ] {
        assert!(CaptionTrack::parse(source, CaptionFormat::Srt).is_err());
    }
    assert!(
        CaptionTrack::parse("", CaptionFormat::Srt)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn unicode_roundtrip_and_export_after_edit() {
    let mut track = CaptionTrack::default();
    track.add(
        Time::from_millis(123),
        Time::from_millis(4567),
        "Grüße\nПривет 🌍".into(),
    );
    for format in [CaptionFormat::Srt, CaptionFormat::WebVtt] {
        let written = track.export(format);
        let read = CaptionTrack::parse(&written, format).unwrap();
        assert_eq!(read.cues[0].text, track.cues[0].text);
        assert_eq!(read.cues[0].start, track.cues[0].start);
        assert_eq!(read.cues[0].end, track.cues[0].end);
    }
}

#[test]
fn unused_captions_do_not_change_project_format() {
    let mut project = Project::default();
    assert_eq!(project.required_version(), 1);
    assert!(!project.to_json(None).unwrap().contains("captions"));
    project
        .timeline
        .captions
        .add(Time::ZERO, Time::from_millis(500), "a".into());
    assert_eq!(project.required_version(), 3);
    let json = project.to_json(None).unwrap();
    assert_eq!(Project::from_json(&json, None).unwrap(), project);
}

#[test]
fn captions_follow_range_deletion_and_speed() {
    let mut timeline = Timeline::with_tracks(1);
    timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(10000),
                ClipSource::Color([0; 4]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    timeline
        .captions
        .add(Time::from_millis(3000), Time::from_millis(7000), "a".into());
    timeline
        .delete_range(Time::from_millis(1000), Time::from_millis(2000), None, true)
        .unwrap();
    assert_eq!(
        (
            timeline.captions.cues[0].start,
            timeline.captions.cues[0].end
        ),
        (Time::from_millis(2000), Time::from_millis(6000))
    );
    timeline
        .speed_range(
            Time::ZERO,
            Time::from_millis(8000),
            Speed::from_factor(2.0),
            None,
            None,
        )
        .unwrap();
    assert_eq!(
        (
            timeline.captions.cues[0].start,
            timeline.captions.cues[0].end
        ),
        (Time::from_millis(1000), Time::from_millis(3000))
    );
}

fn recording(start: f64, duration: f64) -> Clip {
    Clip::new(
        Time::from_seconds(start),
        Time::from_seconds(duration),
        ClipSource::Media {
            media: crate::MediaId(1),
            video_stream: Some(0),
            audio_stream: None,
        },
        Time::ZERO,
        Some(Time::from_seconds(60.0)),
    )
}

#[test]
fn split_speed_move_and_magnetic_pack_keep_cues_on_content() {
    let s = Time::from_seconds;
    let mut timeline = Timeline::with_tracks(1);
    let clip = timeline.insert_clip(0, recording(2.0, 8.0)).unwrap();
    timeline.captions.add(s(3.0), s(9.0), "words".into());
    let tail = timeline.split(&[clip], s(6.0)).unwrap()[0];
    assert_eq!(timeline.captions.cues.len(), 2);
    timeline.move_clips(&[tail], s(3.0), 0).unwrap();
    assert_eq!(
        (
            timeline.captions.cues[1].start,
            timeline.captions.cues[1].end
        ),
        (s(9.0), s(12.0))
    );
    timeline
        .set_speed(&[tail], Speed::from_factor(2.0), None)
        .unwrap();
    assert_eq!(
        (
            timeline.captions.cues[1].start,
            timeline.captions.cues[1].end
        ),
        (s(9.0), s(10.5))
    );
    timeline.set_magnetic(0, true).unwrap();
    assert_eq!(
        (
            timeline.captions.cues[0].start,
            timeline.captions.cues[0].end
        ),
        (s(1.0), s(4.0))
    );
    assert_eq!(
        (
            timeline.captions.cues[1].start,
            timeline.captions.cues[1].end
        ),
        (s(4.0), s(5.5))
    );
    timeline.ripple_delete_clips(&[clip]).unwrap();
    assert_eq!(timeline.captions.cues.len(), 1);
    assert_eq!(
        (
            timeline.captions.cues[0].start,
            timeline.captions.cues[0].end
        ),
        (s(0.0), s(1.5))
    );
}

#[test]
fn freeze_hold_and_still_resize_move_caption_time_once() {
    let s = Time::from_seconds;
    let mut timeline = Timeline::with_tracks(1);
    let clip = timeline.insert_clip(0, recording(0.0, 8.0)).unwrap();
    timeline.captions.add(s(1.0), s(7.0), "words".into());
    let still = timeline.freeze_frame(s(3.0), s(2.0)).unwrap()[0];
    assert_eq!(
        (
            timeline.captions.cues[0].start,
            timeline.captions.cues[0].end
        ),
        (s(1.0), s(9.0))
    );
    timeline.set_still_length(still, s(1.0)).unwrap();
    assert_eq!(timeline.captions.cues[0].end, s(8.0));
    timeline
        .hold_frame(clip, crate::Edge::Start, s(1.0), crate::FrameRate::FPS_30)
        .unwrap();
    assert_eq!(
        (
            timeline.captions.cues[0].start,
            timeline.captions.cues[0].end
        ),
        (s(2.0), s(9.0))
    );
}

fn spans(timeline: &Timeline) -> Vec<(f64, f64)> {
    timeline
        .captions
        .cues
        .iter()
        .map(|c| (c.start.as_seconds(), c.end.as_seconds()))
        .collect()
}

#[test]
fn cue_across_two_clips_keeps_the_untouched_tail_on_move_speed_and_trim() {
    let s = Time::from_seconds;
    let mut base = Timeline::with_tracks(2);
    let first = base.insert_clip(0, recording(0.0, 4.0)).unwrap();
    base.insert_clip(0, recording(4.0, 4.0)).unwrap();
    base.captions.add(s(1.0), s(7.0), "across the cut".into());
    let mut tl = base.clone();
    tl.move_clips(&[first], s(10.0), 1).unwrap();
    assert_eq!(spans(&tl), [(4.0, 7.0), (11.0, 14.0)]);
    assert!(tl.captions.cues.iter().all(|c| c.text == "across the cut"));
    tl.validate().unwrap();
    let mut tl = base.clone();
    tl.set_speed(&[first], Speed::from_factor(2.0), None)
        .unwrap();
    assert_eq!(spans(&tl), [(0.5, 5.0)]);
    let mut tl = base.clone();
    tl.retime_edge(&[first], crate::Edge::End, s(2.0)).unwrap();
    assert_eq!(spans(&tl), [(0.5, 5.0)]);
    let mut tl = base.clone();
    tl.trim_end(first, s(2.0)).unwrap();
    assert_eq!(spans(&tl), [(1.0, 2.0), (4.0, 7.0)]);
    tl.trim_start(first, s(1.5)).unwrap();
    assert_eq!(spans(&tl), [(1.5, 2.0), (4.0, 7.0)]);
    let mut tl = base.clone();
    tl.ripple_delete_clips(&[first]).unwrap();
    assert_eq!(spans(&tl), [(0.0, 3.0)]);
    let mut tl = base;
    tl.delete_clips(&[first]).unwrap();
    assert_eq!(spans(&tl), [(4.0, 7.0)]);
}

#[test]
fn packing_spanning_cues_closes_gaps_and_ignores_backgrounds() {
    let s = Time::from_seconds;
    let mut tl = Timeline::with_tracks(2);
    tl.insert_clip(
        0,
        Clip::new(
            Time::ZERO,
            s(30.0),
            ClipSource::Color([0; 4]),
            Time::ZERO,
            None,
        ),
    )
    .unwrap();
    tl.insert_clip(1, recording(2.0, 4.0)).unwrap();
    tl.insert_clip(1, recording(8.0, 4.0)).unwrap();
    tl.captions.add(s(3.0), s(10.0), "across a gap".into());
    tl.set_magnetic(1, true).unwrap();
    assert_eq!(spans(&tl), [(1.0, 6.0)]);
}

#[test]
fn linked_audio_video_and_overlapping_cues_are_mapped_once() {
    let s = Time::from_seconds;
    let mut tl = Timeline::with_tracks(2);
    let first = tl.insert_clip(0, recording(0.0, 8.0)).unwrap();
    let second = tl.insert_clip(1, recording(0.0, 8.0)).unwrap();
    tl.captions.add(s(1.0), s(5.0), "one".into());
    tl.captions.add(s(3.0), s(7.0), "two".into());
    tl.set_speed(&[first, second], Speed::from_factor(2.0), None)
        .unwrap();
    assert_eq!(spans(&tl), [(0.5, 2.5), (1.5, 3.5)]);
    let before = tl.clone();
    assert_eq!(tl.split(&[first], s(9.0)), Err(crate::EditError::Nothing));
    assert_eq!(tl, before, "a no-op split never fragments cues");
    tl.tracks[0].locked = true;
    let before = tl.clone();
    assert_eq!(
        tl.move_clips(&[first], s(1.0), 0),
        Err(crate::EditError::Locked)
    );
    assert_eq!(
        tl, before,
        "failed operations leave cues and clips untouched"
    );
}

#[test]
fn non_ripple_range_delete_retains_both_caption_sides_and_undo_is_one_step() {
    let s = Time::from_seconds;
    let mut project = Project::default();
    project
        .timeline
        .insert_clip(0, recording(0.0, 8.0))
        .unwrap();
    project
        .timeline
        .captions
        .add(s(1.0), s(7.0), "words".into());
    let mut editor = crate::Editor::new(project.clone());
    editor
        .apply("Delete range", |p| {
            p.timeline.delete_range(s(2.0), s(4.0), None, false)
        })
        .unwrap();
    assert_eq!(spans(&editor.project().timeline), [(1.0, 2.0), (4.0, 7.0)]);
    assert!(editor.undo());
    assert_eq!(editor.project(), &project);
    assert!(!editor.can_undo());
    assert!(editor.redo());
    assert_eq!(spans(&editor.project().timeline), [(1.0, 2.0), (4.0, 7.0)]);
}

#[test]
fn each_phase_nine_field_requires_version_three_and_roundtrips() {
    let changes: [fn(&mut Clip); 5] = [
        |clip| {
            clip.transform
                .behaviors
                .push(crate::behavior::Behavior::new(
                    crate::behavior::BehaviorKind::Fade,
                    crate::behavior::BehaviorPhase::Entry,
                    clip.duration,
                ))
        },
        |clip| {
            clip.transform.motion_path = Some(crate::motion::MotionPath::new(
                vec![[0.0, 0.0], [1.0, 1.0]],
                clip.duration,
            ))
        },
        |clip| clip.transform.corner_pin = Some(crate::motion::CornerPin::default()),
        |clip| {
            clip.effects.matte = Some(crate::matte::Matte {
                source: crate::matte::MatteSource::Media(crate::MediaId(42)),
                mode: crate::matte::MatteMode::Luma,
            })
        },
        |clip| {
            let mut annotation = crate::Annotation::text("sketch");
            annotation.sketch = Some(crate::sketch::Sketch::default());
            clip.source = ClipSource::Annotation(Box::new(annotation));
        },
    ];
    for change in changes {
        let mut project = Project::default();
        let id = project
            .timeline
            .insert_clip(0, recording(0.0, 4.0))
            .unwrap();
        assert_eq!(project.required_version(), 1);
        let r = project.timeline.find(id).unwrap();
        change(&mut project.timeline.tracks[r.track].clips[r.index]);
        assert_eq!(project.required_version(), 3);
        let json = project.to_json(None).unwrap();
        assert_eq!(Project::from_json(&json, None).unwrap(), project);
    }
}
