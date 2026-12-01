use super::*;
use crate::mixer::SOURCES_OPENED;

#[test]
fn noncanonical_output_rates_are_rejected_before_creating_a_mixer() {
    let project = Arc::new(Project::default());
    let track = project.timeline.tracks[0].id;
    for rate in [44_100, 48_001, 0, 1, 96_000, u32::MAX] {
        assert_eq!(
            TrackBusMixer::new(project.clone(), rate, track).err(),
            Some(TrackBusError::InvalidRate),
            "only the canonical analysis rate is supported, got {rate}"
        );
    }
}

#[test]
fn missing_track_invalid_rate_and_invalid_request_do_not_advance_or_decode() {
    let fixture = Fixture::new(8_000, |i| [0.0625 + i as f32 / 4_194_304.0, -0.125]);
    let project = Arc::new(fixture.project());
    let track = project.timeline.tracks[0].id;
    let opened = SOURCES_OPENED.get();
    assert_eq!(
        TrackBusMixer::new(project.clone(), RATE, TrackId(u64::MAX)).err(),
        Some(TrackBusError::MissingTrack)
    );
    assert_eq!(
        TrackBusMixer::new(project.clone(), 0, track).err(),
        Some(TrackBusError::InvalidRate)
    );
    assert_eq!(SOURCES_OPENED.get(), opened);
    let mut bus = TrackBusMixer::new(project.clone(), RATE, track).unwrap();
    let mut first = vec![99.0; 137 * 2];
    bus.render_interruptible(0, &mut first, || false).unwrap();
    let opened = SOURCES_OPENED.get();
    for wrong in [0, 136, 138, u64::MAX] {
        let mut out = vec![99.0; 480 * 2];
        assert_eq!(
            bus.render_interruptible(wrong, &mut out, || panic!("invalid request polled")),
            Err(TrackBusError::NonContiguous)
        );
        assert!(out.iter().all(|sample| *sample == 99.0));
        assert_eq!(bus.position(), 137);
    }
    let mut odd = [99.0; 3];
    assert_eq!(
        bus.render_interruptible(137, &mut odd, || panic!("invalid buffer polled")),
        Err(TrackBusError::InvalidBuffer)
    );
    assert_eq!(odd, [99.0; 3]);
    bus.render_interruptible(137, &mut [], || panic!("empty request polled"))
        .unwrap();
    assert_eq!(SOURCES_OPENED.get(), opened);
    let mut continued = vec![99.0; 480 * 2];
    bus.render_interruptible(137, &mut continued, || false)
        .unwrap();
    near(&continued, &fixture.source[274..1234], 0.0);
    assert_eq!(bus.position(), 617);
}

#[test]
fn muted_and_empty_targets_are_known_silence_but_other_tracks_still_mix() {
    let fixture = Fixture::new(8_000, |_| [0.125, -0.0625]);
    let project = fixture.project();
    let empty = project.timeline.tracks[1].id;
    let mut bus = TrackBusMixer::new(Arc::new(project.clone()), RATE, empty).unwrap();
    let mut out = vec![99.0; 480 * 2];
    bus.render_interruptible(0, &mut out, || false).unwrap();
    assert!(out.iter().all(|sample| *sample == 0.0));
    assert!(
        !bus.mixer.voices.is_empty(),
        "an empty tap must not filter the real mix"
    );
    near(&bus.sum, &[0.125, -0.0625].repeat(480), 0.0);
    let mut muted = project;
    let track = muted.timeline.tracks[0].id;
    muted.timeline.tracks[0].muted = true;
    assert!(
        render(muted, track, 480, 137)
            .iter()
            .all(|sample| *sample == 0.0)
    );
}

#[test]
fn reset_restarts_zero_origin_and_reuses_scratch() {
    let fixture = Fixture::new(8_000, |i| [i as f32 / 32_768.0, -0.125]);
    let project = fixture.project();
    let track = project.timeline.tracks[0].id;
    let mut bus = TrackBusMixer::new(Arc::new(project), RATE, track).unwrap();
    let mut first = vec![99.0; 480 * 2];
    bus.render_interruptible(0, &mut first, || false).unwrap();
    let allocation = bus.sum.as_ptr();
    let capacity = bus.sum.capacity();
    let mut later = first.clone();
    bus.render_interruptible(480, &mut later, || false).unwrap();
    assert_eq!(bus.sum.as_ptr(), allocation);
    assert_eq!(bus.sum.capacity(), capacity);
    bus.reset();
    assert_eq!(bus.position(), 0);
    bus.render_interruptible(0, &mut later, || false).unwrap();
    near(&later, &first, 0.0);
    assert_eq!(bus.sum.as_ptr(), allocation);
}

#[test]
fn cancelled_partial_decode_clears_output_and_restarts_from_zero() {
    let fixture = Fixture::new(96_000, |i| [0.0625 + i as f32 / 4_194_304.0, -0.125]);
    let project = fixture.project();
    let track = project.timeline.tracks[0].id;
    let mut bus = TrackBusMixer::new(Arc::new(project.clone()), RATE, track).unwrap();
    let mut out = vec![99.0; 48_000 * 2];
    let opened = SOURCES_OPENED.get();
    let polls = Cell::new(0);
    assert_eq!(
        bus.render_interruptible(0, &mut out, || {
            polls.set(polls.get() + 1);
            polls.get() == 32
        }),
        Err(TrackBusError::Interrupted)
    );
    assert_eq!(polls.get(), 32, "cancellation stays latched");
    assert!(
        SOURCES_OPENED.get() > opened,
        "exercise cancellation after actual source opening"
    );
    assert!(out.iter().all(|sample| *sample == 0.0));
    assert!(bus.sum.iter().all(|sample| *sample == 0.0));
    assert!(bus.mixer.voices.is_empty() && bus.mixer.duckers.is_empty());
    assert_eq!(bus.position(), 0);
    let mut retry = vec![99.0; 480 * 2];
    bus.render_interruptible(0, &mut retry, || false).unwrap();
    near(&retry, &render(project, track, 480, 137), 0.0);
}

#[test]
fn cancellation_before_work_decodes_nothing_and_overflow_is_atomic() {
    let project = Arc::new(Project::default());
    let track = project.timeline.tracks[0].id;
    let mut bus = TrackBusMixer::new(project, RATE, track).unwrap();
    let opened = SOURCES_OPENED.get();
    let mut out = [99.0; 2];
    assert_eq!(
        bus.render_interruptible(0, &mut out, || true),
        Err(TrackBusError::Interrupted)
    );
    assert_eq!(out, [0.0; 2]);
    assert_eq!(SOURCES_OPENED.get(), opened);
    bus.next = u64::MAX;
    out = [99.0; 2];
    assert_eq!(
        bus.render_interruptible(u64::MAX, &mut out, || panic!("overflow polled")),
        Err(TrackBusError::PositionOverflow)
    );
    assert_eq!(out, [99.0; 2]);
    assert_eq!(bus.position(), u64::MAX);
}

#[test]
fn generated_click_feedback_stays_in_normal_output_and_outside_track_bus() {
    let mut fixture = Fixture::new(8_000, |_| [0.0; 2]);
    let mut project = fixture.project();
    project.media[0].cursor = Some(fixture.clicks());
    // The source remains a generated audio file; only screen metadata routes clicks.
    project.media[0].info.video.push(ct_model::VideoStreamInfo {
        index: 1,
        width: 320,
        height: 200,
        frame_rate: None,
        codec: "generated-metadata".into(),
        pixel_format: "rgba".into(),
        rotation: 0,
        bit_rate: None,
        title: None,
    });
    let clip = &mut project.timeline.tracks[0].clips[0];
    if let ClipSource::Media { video_stream, .. } = &mut clip.source {
        // Only metadata routing is used; this test never opens a video decoder.
        *video_stream = Some(1);
    }
    clip.cursor.click_sound = Some(ct_model::cursor_effects::ClickSound { volume: 1.0 });
    let track = project.timeline.tracks[0].id;
    let tap = render(project.clone(), track, 8_000, 480);
    assert!(tap.iter().all(|sample| *sample == 0.0));
    let mut normal = vec![0.0; 8_000 * 2];
    OfflineMixer::new(Arc::new(project.clone()), RATE).render(Time::ZERO, &mut normal);
    assert!(
        normal.iter().any(|sample| sample.abs() > 0.05),
        "the click must still be audible"
    );
    let mut reference = OfflineMixer::new(Arc::new(project), RATE);
    let mut sum = vec![0.0; (8_000 + reference.master.latency()) * 2];
    reference.mix(0, &mut sum);
    let snapshot = reference.project.clone();
    reference.click_audio.mix(&snapshot, 0, RATE, &mut sum);
    let latency = reference.master.latency();
    reference.master.process(&mut sum);
    near(&normal, &sum[latency * 2..], 0.0);
}
