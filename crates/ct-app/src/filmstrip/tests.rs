use super::*;
use crossbeam_channel::bounded;

#[test]
fn disabling_filmstrips_cancels_pending_work_and_stops_new_requests() {
    let (mut cache, jobs, _) = fixture();
    cache.begin_frame();
    cache.request(&source(), Time::ZERO);
    let job = jobs.try_recv().unwrap();
    cache.set_enabled(false);
    assert!(!job.wanted.load(Ordering::Relaxed));
    assert!(
        cache.is_busy(),
        "canceled decoder still owns its work guard"
    );
    cache.request(&source(), Time::ZERO);
    assert!(jobs.try_recv().is_err());
    drop(job);
    assert!(!cache.is_busy());
    cache.set_enabled(true);
    cache.request(&source(), Time::ZERO);
    assert!(jobs.try_recv().is_ok());
}

fn fixture() -> (
    FilmstripCache,
    Receiver<Job>,
    crossbeam_channel::Sender<Completed>,
) {
    let (jobs, rx) = bounded(MAX_PENDING);
    let (tx, results) = bounded(MAX_RESULTS);
    (
        FilmstripCache::from_channels(egui::Context::default(), jobs, results),
        rx,
        tx,
    )
}

fn source() -> Source {
    Source {
        media: MediaId(1),
        generation: 1,
        path: "video.mkv".into(),
        stream: 0,
        rotation: 0,
    }
}

fn complete(job: Job, value: u8) -> Completed {
    Completed {
        key: job.key,
        ticket: job.ticket,
        frame: Some(ct_media::VideoFrame {
            pts: Time::ZERO,
            width: 1,
            height: 1,
            rgba: vec![value, 0, 0, 255],
        }),
    }
}

#[test]
fn duplicate_requests_share_work_and_offscreen_jobs_are_cancelled() {
    let (mut cache, jobs, _) = fixture();
    cache.begin_frame();
    for _ in 0..4 {
        assert!(cache.request(&source(), Time::ZERO).is_none());
    }
    assert_eq!(cache.pending.len(), 1);
    let job = jobs.try_recv().unwrap();
    assert!(jobs.try_recv().is_err());
    cache.end_frame();
    assert!(job.wanted.load(Ordering::Relaxed));
    cache.begin_frame();
    cache.end_frame();
    assert!(!job.wanted.load(Ordering::Relaxed));
    assert!(
        cache.is_busy(),
        "the worker has not acknowledged cancellation"
    );
    drop(job);
    assert!(!cache.is_busy());
}

#[test]
fn replacement_stream_change_and_clear_never_show_old_results() {
    let (mut cache, jobs, results) = fixture();
    cache.begin_frame();
    cache.request(&source(), Time::ZERO);
    let old = jobs.try_recv().unwrap();
    cache.clear();
    cache.request(&source(), Time::ZERO);
    let current = jobs.try_recv().unwrap();
    results.send(complete(old, 20)).unwrap();
    cache.begin_frame();
    assert!(cache.request(&source(), Time::ZERO).is_none());
    results.send(complete(current, 200)).unwrap();
    cache.begin_frame();
    let original = cache.request(&source(), Time::ZERO).unwrap();
    let mut replacement = source();
    replacement.generation += 1;
    assert!(cache.request(&replacement, Time::ZERO).is_none());
    replacement = source();
    replacement.stream = 1;
    assert!(cache.request(&replacement, Time::ZERO).is_none());
    assert_eq!(
        cache.request(&source(), Time::ZERO).unwrap().id(),
        original.id()
    );
}

#[test]
fn queue_and_lru_remain_bounded_during_repeated_zoom_requests() {
    let (mut cache, jobs, results) = fixture();
    cache.begin_frame();
    for n in 0..MAX_PENDING * 2 {
        cache.request(&source(), Time(n as i64));
    }
    assert_eq!(cache.pending.len(), MAX_PENDING);
    assert_eq!(jobs.len(), MAX_PENDING);
    cache.clear();
    cache.begin_frame();
    cache.request(&source(), Time(999));
    assert!(
        cache.is_busy(),
        "cancelled queue entries still need to drain"
    );
    assert!(
        cache.pending.is_empty(),
        "a full queue never blocks to submit"
    );
    let _ = jobs.try_iter().collect::<Vec<_>>();
    for n in 0..MAX_TEXTURES + 20 {
        cache.begin_frame();
        cache.request(&source(), Time(n as i64));
        results
            .send(complete(jobs.try_recv().unwrap(), n as u8))
            .unwrap();
        cache.begin_frame();
        assert!(cache.request(&source(), Time(n as i64)).is_some());
        cache.end_frame();
    }
    assert_eq!(cache.ready.len(), MAX_TEXTURES);
    assert!(cache.is_busy(), "the final uploaded texture is settling");
    cache.begin_frame();
    cache.end_frame();
    assert!(
        cache.is_busy(),
        "egui runs a second frame for the last result"
    );
    cache.begin_frame();
    cache.end_frame();
    assert!(!cache.is_busy());
}

#[test]
fn failed_frames_use_fallback_without_repeated_requests() {
    let (mut cache, jobs, results) = fixture();
    cache.begin_frame();
    cache.request(&source(), Time::ZERO);
    let job = jobs.try_recv().unwrap();
    results
        .send(Completed {
            key: job.key,
            ticket: job.ticket,
            frame: None,
        })
        .unwrap();
    drop(job._outstanding);
    cache.begin_frame();
    assert!(cache.request(&source(), Time::ZERO).is_none());
    assert!(
        cache.is_busy(),
        "fallback completion also settles its repaint"
    );
    cache.begin_frame();
    assert!(cache.request(&source(), Time::ZERO).is_none());
    assert!(cache.is_busy(), "egui runs a second frame for the result");
    cache.begin_frame();
    assert!(cache.request(&source(), Time::ZERO).is_none());
    assert!(!cache.is_busy());
    assert!(jobs.try_recv().is_err());
}

#[test]
fn only_published_results_ask_for_frames() {
    use std::sync::atomic::AtomicUsize;
    use std::time::{Duration, Instant};

    let ctx = Context::default();
    let requests = Arc::new(AtomicUsize::new(0));
    let counted = requests.clone();
    ctx.set_request_repaint_callback(move |_| {
        counted.fetch_add(1, Ordering::Relaxed);
    });
    let (jobs, receiver) = bounded(MAX_PENDING);
    let (sender, results) = bounded(MAX_RESULTS);
    let mut cache = FilmstripCache::from_channels(ctx.clone(), jobs, results);
    let missing = Source {
        path: "no-such-filmstrip-source.mkv".into(),
        ..source()
    };
    cache.begin_frame();
    for tick in 0..4 {
        cache.request(&missing, Time(tick));
    }
    // Leaving the viewport cancels the queued work before the worker gets to it.
    cache.clear();
    let stop = cache.stop.clone();
    let worker = std::thread::spawn(move || worker::run(receiver, sender, ctx, stop));
    let deadline = Instant::now() + Duration::from_secs(10);
    while cache.is_busy() {
        assert!(Instant::now() < deadline, "cancelled work did not drain");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(
        requests.load(Ordering::Relaxed),
        0,
        "cancelled work has nothing to show, so it must not ask for frames"
    );
    // A completed request (here the missing file's fallback) asks for its frame.
    cache.request(&missing, Time::ZERO);
    while cache.results.is_empty() {
        assert!(Instant::now() < deadline, "the request did not complete");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(cache.is_busy(), "a published result is waiting to be shown");
    while requests.load(Ordering::Relaxed) == 0 {
        assert!(Instant::now() < deadline, "the result asked for no frame");
        std::thread::sleep(Duration::from_millis(1));
    }
    drop(cache);
    worker.join().unwrap();
}

#[test]
fn consumed_results_settle_over_both_frames_egui_runs_for_them() {
    // egui answers an immediate repaint request with two frames: the one that
    // consumes the result and the next. Until both have run, more frames come.
    let (mut cache, jobs, results) = fixture();
    cache.begin_frame();
    cache.request(&source(), Time::ZERO);
    results
        .send(complete(jobs.try_recv().unwrap(), 200))
        .unwrap();
    assert!(cache.is_busy());
    for frame in 0..2 {
        cache.begin_frame();
        assert!(cache.request(&source(), Time::ZERO).is_some());
        cache.end_frame();
        assert!(cache.is_busy(), "frame {frame} after the result");
    }
    cache.begin_frame();
    cache.end_frame();
    assert!(!cache.is_busy());
}

#[test]
fn results_of_cancelled_requests_still_settle() {
    // The request left the viewport after the worker had decoded it: the result
    // is dropped, but its repaint request still runs frames.
    let (mut cache, jobs, results) = fixture();
    cache.begin_frame();
    cache.request(&source(), Time::ZERO);
    let job = jobs.try_recv().unwrap();
    cache.end_frame();
    cache.begin_frame();
    cache.end_frame();
    assert!(cache.pending.is_empty());
    results.send(complete(job, 10)).unwrap();
    assert!(cache.is_busy(), "an unread result is not settled");
    for _ in 0..2 {
        cache.begin_frame();
        cache.end_frame();
        assert!(cache.is_busy());
    }
    cache.begin_frame();
    cache.end_frame();
    assert!(!cache.is_busy());
    assert!(cache.ready.is_empty(), "a cancelled result is never shown");
}

#[test]
fn clear_waits_for_queued_work_to_acknowledge_cancellation() {
    let (mut cache, jobs, _) = fixture();
    cache.begin_frame();
    cache.request(&source(), Time::ZERO);
    let job = jobs.try_recv().unwrap();
    cache.clear();
    assert!(!job.wanted.load(Ordering::Relaxed));
    assert!(
        cache.is_busy(),
        "an in-flight decoder may still own its source"
    );
    drop(job);
    assert!(!cache.is_busy());
}

#[test]
fn idle_worker_releases_real_files_after_clear_and_normal_completion() {
    use ct_media::{MediaWriter, RateControl, VideoSettings};
    use ct_model::FrameRate;
    use std::time::{Duration, Instant};

    let target = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    std::fs::create_dir_all(&target).unwrap();
    let folder = tempfile::Builder::new()
        .prefix("filmstrip-release-")
        .tempdir_in(target)
        .unwrap();
    let path = folder.path().join("source.mkv");
    let video = VideoSettings {
        encoder: "ffv1".into(),
        width: 32,
        height: 16,
        frame_rate: FrameRate::FPS_30,
        rate: RateControl::Quality(0),
        keyframe_interval: Some(1),
        preset: None,
    };
    let mut writer = MediaWriter::create(&path, Some(&video), None, &[]).unwrap();
    for _ in 0..3 {
        writer
            .write_video(&[200, 30, 20, 255].repeat(32 * 16), 32, 16)
            .unwrap();
    }
    writer.finish().unwrap();

    let ctx = Context::default();
    let (jobs, receiver) = bounded(MAX_PENDING);
    let (sender, results) = bounded(MAX_RESULTS);
    let mut cache = FilmstripCache::from_channels(ctx.clone(), jobs, results);
    let mut source = Source {
        path: path.clone(),
        ..source()
    };
    cache.begin_frame();
    for tick in 0..MAX_PENDING {
        cache.request(&source, Time(tick as i64));
    }
    let stop = cache.stop.clone();
    let worker = std::thread::spawn(move || worker::run(receiver, sender, ctx, stop));
    let deadline = Instant::now() + Duration::from_secs(10);
    while cache.results.len() < MAX_RESULTS {
        assert!(
            Instant::now() < deadline,
            "real decoding did not fill the bounded result queue"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    // Backpressure keeps real decoder work alive when the document is cleared.
    cache.clear();
    while cache.is_busy() {
        assert!(
            Instant::now() < deadline,
            "cancelled work did not release its decoder"
        );
        cache.begin_frame();
        cache.end_frame();
        std::thread::sleep(Duration::from_millis(1));
    }
    let renamed = folder.path().join("renamed.mkv");
    std::fs::rename(&path, &renamed).unwrap();

    // The same live worker must also release an ordinary completed request.
    source.path = renamed.clone();
    source.generation += 1;
    let mut decoded = false;
    loop {
        cache.begin_frame();
        decoded |= cache.request(&source, Time::ZERO).is_some();
        cache.end_frame();
        if decoded && !cache.is_busy() {
            break;
        }
        assert!(Instant::now() < deadline, "normal request did not settle");
        std::thread::sleep(Duration::from_millis(1));
    }
    std::fs::remove_file(renamed).unwrap();
    drop(cache);
    worker.join().unwrap();
}

#[test]
fn source_times_follow_trim_speed_freeze_and_selected_stream() {
    use ct_model::{FrameRate, Speed, media::VideoStreamInfo};
    let t = Time::from_seconds;
    let mut clip = Clip::new(
        t(10.0),
        t(4.0),
        ClipSource::Media {
            media: MediaId(1),
            video_stream: Some(1),
            audio_stream: None,
        },
        t(2.0),
        Some(t(12.0)),
    );
    let mut info = MediaInfo {
        duration: t(12.0),
        container: "mkv".into(),
        file_size: 10,
        video: vec![VideoStreamInfo {
            index: 1,
            width: 160,
            height: 90,
            frame_rate: Some(FrameRate::FPS_30),
            codec: "ffv1".into(),
            pixel_format: "rgba".into(),
            rotation: 0,
            bit_rate: None,
            title: None,
        }],
        audio: vec![],
        is_still_image: false,
    };
    clip.speed = Speed::from_factor(2.0);
    assert_eq!(source_time(&clip, t(11.0), &info), Some(t(4.0)));
    assert_eq!(source_time(&clip, t(9.0), &info), Some(t(2.0)));
    clip.start = t(12.0);
    clip.source_in = t(6.0);
    clip.duration = t(2.0);
    assert_eq!(source_time(&clip, t(13.0), &info), Some(t(8.0)));
    clip.speed = Speed::STILL;
    assert_eq!(source_time(&clip, t(13.8), &info), Some(t(6.0)));
    info.video[0].index = 0;
    assert_eq!(source_time(&clip, t(13.8), &info), None);
    info.video[0].index = 1;
    info.is_still_image = true;
    info.duration = Time::ZERO;
    assert_eq!(source_time(&clip, t(13.8), &info), Some(Time::ZERO));
}
