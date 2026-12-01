use super::*;

use crate::ffmpeg_tools;

#[test]
fn bin_thumbnail_matches_first_video_even_when_camera_is_ffmpeg_best() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("screen-and-camera.mkv");
    let result = std::process::Command::new(ffmpeg_tools::tool("ffmpeg"))
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=red:s=64x48:r=10:d=1",
            "-f",
            "lavfi",
            "-i",
            "color=blue:s=128x96:r=10:d=1",
            "-map",
            "0:v",
            "-map",
            "1:v",
            "-c:v",
            "ffv1",
            "-disposition:v:0",
            "0",
            "-disposition:v:1",
            "default",
            "-metadata:s:v:0",
            "title=Screen",
            "-metadata:s:v:1",
            "title=Webcam",
        ])
        .arg(&path)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "fixture: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        ct_media::VideoDecoder::open(&path, None)
            .unwrap()
            .stream_index(),
        1,
        "the fixture must exercise the differing default stream"
    );
    let info = ct_media::probe(&path).unwrap();
    assert_eq!(info.video[0].index, 0);
    let (jobs, queued) = unbounded();
    let (sender, results) = unbounded();
    let library = MediaLibrary {
        cache: Default::default(),
        entries: Vec::new(),
        next_id: 1,
        reserved_ids: Default::default(),
        jobs,
        results: results.clone(),
        cancel: Arc::new(AtomicBool::new(false)),
        ready: Vec::new(),
        next_generation: 0,
        settling: 0,
    };
    assert!(library.queue_assets(MediaId(1), 0, &path, &info));
    drop(library);
    worker(
        queued,
        sender,
        Context::default(),
        Arc::new(AtomicBool::new(false)),
        Default::default(),
    );
    let (_, result) = results.recv().unwrap();
    let JobResult::Thumbnail(_, Ok(frame)) = result else {
        panic!("thumbnail result");
    };
    assert!(
        frame.rgba[0] > 200 && frame.rgba[2] < 30,
        "the bin and screen filmstrip fallback need screen red, got {:?}",
        &frame.rgba[..4]
    );
    let legacy = ct_media::thumbnail(&path, Time::ZERO, 320, 180).unwrap();
    assert!(
        legacy.rgba[2] > 200,
        "the legacy best-stream API keeps its contract"
    );
    let config = crate::media_cache::CacheConfig {
        directory: directory.path().join("cache"),
        max_bytes: 1024 * 1024,
    };
    let cache = crate::media_cache::MediaCache::default();
    cache.configure(Some(config.clone()));
    for stream in [Some(0), Some(1), None] {
        cache
            .thumbnail_stream(&path, stream, Time::ZERO, [320, 180], || {
                ct_media::thumbnail_stream(&path, stream, Time::ZERO, 320, 180)
                    .map_err(|error| error.to_string())
            })
            .unwrap();
    }
    let reopened = crate::media_cache::MediaCache::default();
    reopened.configure(Some(config));
    for (stream, channel, size) in [
        (Some(0), 0, [64, 48]),
        (Some(1), 2, [128, 96]),
        (None, 2, [128, 96]),
    ] {
        let frame = reopened
            .thumbnail_stream(&path, stream, Time::ZERO, [320, 180], || {
                panic!("cached stream must survive reopening")
            })
            .unwrap();
        assert_eq!([frame.width, frame.height], size);
        assert!(
            frame.rgba[channel] > 200,
            "cache must preserve the requested stream"
        );
    }
}

fn library_with(jobs: Sender<Job>, results: Receiver<(u64, JobResult)>) -> MediaLibrary {
    MediaLibrary {
        cache: Default::default(),
        entries: Vec::new(),
        next_id: 1,
        reserved_ids: Default::default(),
        jobs,
        results,
        cancel: Arc::new(AtomicBool::new(false)),
        ready: Vec::new(),
        next_generation: 0,
        settling: 0,
    }
}

#[test]
fn rotated_media_gets_an_upright_bin_thumbnail_with_its_own_cache_identity() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("source.mkv");
    let path = directory.path().join("portrait.mkv");
    // Left half red, right half blue; then a counterclockwise display matrix.
    for (args, out) in [
        (
            vec![
                "-f",
                "lavfi",
                "-i",
                "color=c=red:s=64x48:r=10:d=1,drawbox=x=32:y=0:w=32:h=48:color=blue:t=fill",
                "-c:v",
                "ffv1",
            ],
            &source,
        ),
        (
            vec![
                "-display_rotation",
                "90",
                "-i",
                source.to_str().unwrap(),
                "-c",
                "copy",
            ],
            &path,
        ),
    ] {
        let result = std::process::Command::new(ffmpeg_tools::tool("ffmpeg"))
            .args(["-v", "error", "-y"])
            .args(args)
            .arg(out)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "fixture: {}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    let info = ct_media::probe(&path).unwrap();
    assert_eq!(info.video[0].rotation, 270);
    let (jobs, queued) = unbounded();
    let (sender, results) = unbounded();
    let library = library_with(jobs, results.clone());
    assert!(library.queue_assets(MediaId(1), 0, &path, &info));
    drop(library);
    worker(
        queued,
        sender,
        Context::default(),
        Arc::new(AtomicBool::new(false)),
        Default::default(),
    );
    let (_, result) = results.recv().unwrap();
    let JobResult::Thumbnail(_, Ok(frame)) = result else {
        panic!("thumbnail result");
    };
    assert_eq!(
        [frame.width, frame.height],
        [48, 64],
        "bin tiles, filmstrip fallbacks and zoom previews need the upright shape"
    );
    let top = frame.pixel(frame.width / 2, 1);
    assert!(top[2] > 200 && top[0] < 50, "upright content: {top:?}");

    let cache = crate::media_cache::MediaCache::default();
    cache.configure(Some(crate::media_cache::CacheConfig {
        directory: directory.path().join("cache"),
        max_bytes: 1024 * 1024,
    }));
    let compute = |rotation| {
        ct_media::thumbnail_display(&path, Some(0), Time::ZERO, rotation, 320, 180)
            .map_err(|error| error.to_string())
    };
    let upright = cache
        .thumbnail_display_with_ticket(&path, Some(0), Time::ZERO, 270, [320, 180], None, || {
            compute(270)
        })
        .unwrap();
    assert_eq!([upright.width, upright.height], [48, 64]);
    // A cached upright picture is never served for another rotation, and back.
    let coded = cache
        .thumbnail_stream(&path, Some(0), Time::ZERO, [320, 180], || compute(0))
        .unwrap();
    assert_eq!([coded.width, coded.height], [64, 48]);
    let cached = cache
        .thumbnail_display_with_ticket(&path, Some(0), Time::ZERO, 270, [320, 180], None, || {
            panic!("the upright thumbnail is cached")
        })
        .unwrap();
    assert_eq!([cached.width, cached.height], [48, 64]);
    assert_eq!(cached.rgba, upright.rgba);
}

#[test]
fn a_panicking_analysis_fails_its_entry_instead_of_ending_the_worker() {
    let path = PathBuf::from("panicking.mkv");
    let jobs = [
        Job::Probe(MediaId(3), 7, path.clone()),
        Job::Thumbnail(MediaId(3), 7, path.clone(), Some(0), 90, Time::ZERO, None),
        Job::Waveform(MediaId(3), 7, path.clone(), 2, None),
        Job::Markers(MediaId(3), 7, path.clone()),
    ];
    for job in jobs {
        let (generation, result) = contained(job, |_| panic!("decoder exploded"));
        assert_eq!(generation, 7);
        let message = match result {
            JobResult::Probed(MediaId(3), Err(message))
            | JobResult::Thumbnail(MediaId(3), Err(message))
            | JobResult::Waveform(MediaId(3), 2, Err(message)) => message,
            JobResult::Markers(MediaId(3), Err(message), reported) => {
                assert_eq!(reported, path);
                message
            }
            _ => panic!("each job reports its own failure"),
        };
        assert_eq!(message, "decoder exploded");
    }

    // The failed probe settles its entry: it no longer reads as analyzing.
    let (jobs, _queued) = unbounded();
    let (tx, results) = unbounded();
    let mut library = library_with(jobs, results);
    let id = library.import([path.clone()])[0];
    let generation = library.get(id).unwrap().generation;
    assert!(library.is_busy());
    let job = Job::Probe(id, generation, path);
    tx.send(contained(job, |_| {
        panic!("{}", String::from("formatted panic"))
    }))
    .unwrap();
    library.poll(&Context::default());
    assert_eq!(
        library.get(id).unwrap().status,
        EntryStatus::Failed("formatted panic".into())
    );
    assert!(!library.is_busy());
}

/// The decoder reads a name with an unpaired surrogate, but a project file cannot
/// store it: the entry fails at once and the file never reaches the project.
#[cfg(windows)]
#[test]
fn a_name_with_an_unpaired_surrogate_fails_without_a_probe() {
    use std::os::windows::ffi::OsStringExt;
    let directory = tempfile::tempdir().unwrap();
    let picture = directory.path().join("red.png");
    let result = std::process::Command::new(ffmpeg_tools::tool("ffmpeg"))
        .args(["-v", "error", "-f", "lavfi", "-i", "color=red:s=32x16"])
        .args(["-frames:v", "1"])
        .arg(&picture)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "fixture: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    let name: Vec<u16> = [0xD800].into_iter().chain("a.png".encode_utf16()).collect();
    let path = directory.path().join(std::ffi::OsString::from_wide(&name));
    std::fs::copy(&picture, &path).unwrap();
    assert!(ct_media::probe(&path).is_ok(), "the decoder reads the file");
    let (jobs, queued) = unbounded();
    let (sender, results) = unbounded();
    let mut library = library_with(jobs, results);
    let id = library.import([path])[0];
    drop(std::mem::replace(&mut library.jobs, unbounded().0));
    worker(
        queued,
        sender,
        Context::default(),
        Arc::new(AtomicBool::new(false)),
        Default::default(),
    );
    library.poll(&Context::default());
    assert_eq!(
        library.get(id).unwrap().status,
        EntryStatus::Failed(ct_i18n::tr("media-path-unstorable"))
    );
    assert!(library.take_ready().is_empty());
    assert!(!library.is_busy());
}
