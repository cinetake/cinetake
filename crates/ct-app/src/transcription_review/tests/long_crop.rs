//! Actual controller admission/ownership with generated complete long PCM.
//! Held recognition is explicit; native output is tested in the opt-in modules.
use super::*;
use crate::actions::Action;
use ct_engine::transcription::{RawSegment, admit_segments, read_audio};
use std::time::{Duration, Instant};

struct LongInput(Option<Fixture>);
impl std::ops::Deref for LongInput {
    type Target = Fixture;
    fn deref(&self) -> &Self::Target {
        self.0.as_ref().unwrap()
    }
}
impl Drop for LongInput {
    fn drop(&mut self) {
        if std::thread::panicking()
            && let Some(fixture) = self.0.take()
        {
            eprintln!(
                "RETAINED_P4_LONG_CONTROLLER={}",
                fixture._directory.keep().display()
            );
        }
    }
}

fn long_app() -> (LongInput, Context, EditorApp) {
    let mut fixture = Fixture::new();
    let frames = 90 * 16_000;
    let mut bytes = fixture.original[..44].to_vec();
    bytes[4..8].copy_from_slice(&(36_u32 + frames * 2).to_le_bytes());
    bytes[40..44].copy_from_slice(&(frames * 2).to_le_bytes());
    for frame in 0..frames {
        let sample: i16 = if frame % 32 < 16 { 4096 } else { -4096 };
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    std::fs::write(&fixture.source, &bytes).unwrap();
    fixture.original = bytes;
    let (ctx, mut app) = fixture.app();
    let info = ct_media::probe(&fixture.source).unwrap();
    assert_eq!(info.duration, Time::from_millis(90_000));
    app.edit("Owned complete long source and short crop", |p| {
        p.media[0].info = info;
        let clip = &mut p.timeline.tracks[0].clips[0];
        clip.start = Time(1_234_567_891);
        clip.source_in = Time(14_112_000_000 - 1); // 320000 samples, ceil to exact 20 s.
        clip.duration = Time(2_116_800_000); // 3 timeline seconds, 6 source seconds.
        clip.source_len = Some(Time::from_millis(90_000));
        clip.speed = ct_model::Speed::from_ppm(2_000_000);
        Ok(())
    })
    .unwrap();
    app.media.reset_for(app.doc.root_project());
    let deadline = Instant::now() + Duration::from_secs(15);
    while app.media.is_busy() || app.media.is_settling() {
        app.media.poll(&ctx);
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(std::fs::read(&fixture.source).unwrap(), fixture.original);
    (LongInput(Some(fixture)), ctx, app)
}

fn held_long(app: &mut EditorApp, ctx: &Context) -> (Arc<Held>, Vec<Cue>) {
    let held = Arc::new(Held {
        status: Mutex::new(worker::Status::Preparing),
        finished: AtomicBool::new(false),
        cancelled: AtomicBool::new(false),
        retired: AtomicBool::new(false),
    });
    let backend = Arc::clone(&held);
    let mut mapped = None;
    assert!(
        can_start(app),
        "P4_LONG_SOURCE_SHORT_CROP_GENERATE_ROUTE_MISSING"
    );
    assert!(start_with(app, ctx, |request, _| {
        assert_eq!(request.stream, 0);
        assert_eq!(request.crop, Time(14_111_999_999)..Time(18_345_599_999));
        let audio = read_audio(&request.path, request.stream, request.crop, &|| false).unwrap();
        assert_eq!(audio.frames, 96_000);
        assert_eq!(audio.origin, Time(14_112_000_000));
        assert_eq!(audio.source_frames, 320_000..416_000);
        assert_eq!(audio.source_timing.output_frames, 1_440_000);
        assert_eq!(audio.source_timing.end, Time(63_504_000_000));
        assert_eq!(
            audio.pcm16,
            (320_000..416_000)
                .map(|i| if i % 32 < 16 { 4096 } else { -4096 })
                .collect::<Vec<i16>>()
        );
        let raw = [RawSegment {
            start_sample: 16_000,
            end_sample: 32_000,
            text: "Literal retained crop".into(),
        }];
        let cues = admit_segments(&raw, &audio, request.clock).unwrap();
        assert_eq!(
            cues,
            [Cue {
                start: Time(1_587_367_892),
                end: Time(1_940_167_892),
                text: "Literal retained crop".into()
            }]
        );
        mapped = Some(cues);
        Ok(Box::new(Fake(backend)))
    }));
    (held, mapped.unwrap())
}

#[test]
fn long_complete_source_short_crop_reaches_generate_review_append_and_one_undo() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (fixture, ctx, mut app) = long_app();
    let before = history(&app);
    let selection = app.state.selection.clone();
    let (held, cues) = held_long(&mut app, &ctx);
    ready(&mut app, &ctx, &held, cues.clone());
    assert_eq!(history(&app), before);
    app.transcription_review.draft.as_mut().unwrap().rows[0]
        .cue
        .text = "Reviewed long source Ω".into();
    let command = registered_generation_command("caption.generate.apply");
    assert!(command.enabled(&app));
    command.execute(&mut app, &ctx);
    let mut expected = before.project.clone();
    expected
        .timeline
        .captions
        .add(cues[0].start, cues[0].end, "Reviewed long source Ω".into());
    assert_eq!(app.root_project(), &expected);
    assert_eq!(app.state.selection, selection);
    assert_eq!(
        app.project().timeline.captions.cue(CaptionId(u64::MAX)),
        before.project.timeline.captions.cue(CaptionId(u64::MAX))
    );
    let applied = app.doc.editor.undo_id();
    assert_ne!(applied, before.undo);
    assert!(!apply(&mut app, &ctx));
    app.execute(&ctx, Action::Undo);
    assert_eq!(app.root_project(), &before.project);
    assert_eq!(app.doc.editor.undo_id(), before.undo);
    app.execute(&ctx, Action::Redo);
    assert_eq!(app.root_project(), &expected);
    assert_eq!(app.doc.editor.undo_id(), applied);
    assert_eq!(std::fs::read(&fixture.source).unwrap(), fixture.original);
}

#[test]
fn long_crop_cancellation_waits_for_retirement_and_changed_returned_source_stays_stale() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (fixture, ctx, mut app) = long_app();
    let (held, cues) = held_long(&mut app, &ctx);
    let before = history(&app);
    cancel(&mut app);
    assert!(held.cancelled.load(Ordering::SeqCst));
    assert!(!start_with(&mut app, &ctx, |_, _| panic!(
        "retirement is required"
    )));
    ready(&mut app, &ctx, &held, cues);
    assert!(held.retired.load(Ordering::SeqCst));
    assert!(!apply(&mut app, &ctx));
    assert_eq!(history(&app), before);
    let (held, cues) = held_long(&mut app, &ctx);
    app.edit("Changed then returned crop", |p| {
        p.timeline.tracks[0].clips[0].source_in += Time(1);
        Ok(())
    })
    .unwrap();
    app.execute(&ctx, Action::Undo);
    let restored = history(&app);
    ready(&mut app, &ctx, &held, cues);
    assert_eq!(app.transcription_review.phase(), Phase::Stale);
    assert!(!apply(&mut app, &ctx));
    assert_eq!(history(&app), restored);
    assert_eq!(std::fs::read(&fixture.source).unwrap(), fixture.original);
}

#[test]
fn long_crop_locked_and_source_span_caps_preserve_history() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (_fixture, ctx, mut app) = long_app();
    assert!(
        can_start(&app),
        "P4_LONG_CROP_LOCK_CONTROL_REQUIRES_POSITIVE_ADMISSION"
    );
    app.edit("Lock generated track", |p| {
        p.timeline.tracks[0].locked = true;
        Ok(())
    })
    .unwrap();
    let locked = history(&app);
    assert!(!can_start(&app));
    assert!(!start_with(&mut app, &ctx, |_, _| panic!(
        "locked owner must not start"
    )));
    assert_eq!(history(&app), locked);
    app.execute(&ctx, Action::Undo);
    assert!(can_start(&app));
    app.edit("Selected source span exceeds sixty seconds at 2x", |p| {
        p.timeline.tracks[0].clips[0].duration = Time::from_millis(30_001);
        Ok(())
    })
    .unwrap();
    assert!(
        !can_start(&app),
        "source duration, not timeline duration, owns the crop cap"
    );
}

#[test]
fn long_crop_metadata_ceiling_accepts_exact_ten_minutes_only() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (fixture, _ctx, mut app) = long_app();
    for (millis, allowed) in [(600_000, true), (600_001, false)] {
        app.edit("Declared metadata admission boundary", |project| {
            project.media[0].info.duration = Time::from_millis(millis);
            Ok(())
        })
        .unwrap();
        app.media.reset_for(app.doc.root_project());
        let media = &app.project().media[0];
        let entry = app.media.get(media.id).unwrap();
        assert_eq!(entry.status, crate::media_library::EntryStatus::Ready);
        assert_eq!(entry.info.as_ref(), Some(&media.info));
        let before = history(&app);
        assert_eq!(
            can_start(&app),
            allowed,
            "declared duration {millis}ms with a six-second selected source span"
        );
        assert_eq!(history(&app), before);
    }
    // This case deliberately tests declared metadata, not a native ten-minute
    // file: the owned source stays the same complete generated 90-second WAV.
    assert_eq!(std::fs::read(&fixture.source).unwrap(), fixture.original);
}

#[test]
fn long_crop_twice_speed_span_accepts_exact_sixty_seconds_only() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (fixture, _ctx, mut app) = long_app();
    for (duration_ticks, expected_span, allowed) in [
        (21_168_000_000, 42_336_000_000, true),
        (21_168_000_001, 42_336_000_002, false),
    ] {
        app.edit("Exact selected source-span boundary at 2x", |project| {
            project.timeline.tracks[0].clips[0].duration = Time(duration_ticks);
            Ok(())
        })
        .unwrap();
        let clip = &app.project().timeline.tracks[0].clips[0];
        assert_eq!(clip.speed.ppm(), 2_000_000);
        let crop = ct_engine::transcription::ClipClock::from_clip(clip)
            .unwrap()
            .source_range()
            .unwrap();
        assert_eq!(crop.start, Time(14_111_999_999));
        assert_eq!(crop.end.ticks() - crop.start.ticks(), expected_span);
        let before = history(&app);
        assert_eq!(
            can_start(&app),
            allowed,
            "source span {expected_span} ticks"
        );
        assert_eq!(history(&app), before);
    }
    // At exact 2x, one integer timeline tick adds two source ticks; a source
    // span of 60s+one tick is not representable by that exact-speed fixture.
    assert_eq!(std::fs::read(&fixture.source).unwrap(), fixture.original);
}

#[test]
fn original_short_source_keeps_eof_intersection_for_long_requested_span() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = LongInput(Some(Fixture::new()));
    let (_ctx, mut app) = fixture.app();
    app.edit(
        "Representable short media with undeclared source length",
        |project| {
            let clip = &mut project.timeline.tracks[0].clips[0];
            clip.source_len = None;
            clip.duration = Time(43_041_600_000); // 61 requested source seconds.
            Ok(())
        },
    )
    .unwrap();
    app.project().timeline.validate().unwrap();
    assert_eq!(app.project().media[0].info.duration, Time(1_411_200_000));
    let clip = &app.project().timeline.tracks[0].clips[0];
    assert_eq!(clip.source_len, None);
    assert_eq!(clip.speed.ppm(), 1_000_000);
    let before = history(&app);
    assert!(
        can_start(&app),
        "original <=60s source admission must preserve actual-EOF intersection"
    );
    let request = super::super::identity::Stamp::capture(&app)
        .unwrap()
        .request();
    assert_eq!(request.crop, Time::ZERO..Time(43_041_600_000));
    let audio = read_audio(&request.path, request.stream, request.crop.clone(), &|| {
        false
    })
    .unwrap();
    assert_eq!(audio.requested_crop, request.crop);
    assert_eq!(audio.source_timing.origin, Time::ZERO);
    assert_eq!(audio.source_timing.output_frames, 32_000);
    assert_eq!(audio.source_timing.end, Time(1_411_200_000));
    assert_eq!(audio.source_frames, 0..32_000);
    assert_eq!(audio.frames, 32_000);
    assert_eq!(audio.origin, Time::ZERO);
    assert_eq!(
        audio.pcm16,
        (0..32_000)
            .map(|i| if i % 32 < 16 { 4096 } else { -4096 })
            .collect::<Vec<i16>>()
    );
    assert!(
        admit_segments(&[], &audio, request.clock)
            .unwrap()
            .is_empty()
    );
    assert_eq!(history(&app), before);
    assert_eq!(std::fs::read(&fixture.source).unwrap(), fixture.original);
}
