//! Owned JSONL/opaque video metadata fixtures; these tests never open a device or
//! decode video/audio. Native audio health remains covered by the mixer cases.
use super::*;
use crate::mixer::{CheckedMixer, OfflineMixer};
use ct_model::{Clip, ClipSource, Group, MediaInfo, MediaItem, media::VideoStreamInfo};
use std::{
    cell::Cell,
    io::Write,
    sync::atomic::{AtomicU64, Ordering},
};

const RATE: u32 = 48_000;

struct Files {
    directory: PathBuf,
    video: PathBuf,
    log: PathBuf,
}
impl Files {
    fn new(bytes: &[u8]) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "ct-checked-click-{}-{nonce}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&directory).unwrap();
        let files = Self {
            video: directory.join("explicit-video.fixture"),
            log: directory.join("explicit.ctcursor"),
            directory,
        };
        // The synthesis consumes the saved video binding, not video pixels. This
        // regular owned file only supplies stable metadata for composition guards.
        std::fs::write(&files.video, b"generated metadata-only source").unwrap();
        std::fs::write(&files.log, bytes).unwrap();
        files
    }

    fn project(&self) -> Project {
        let mut project = Project::default();
        project.media.push(MediaItem {
            id: MediaId(7),
            path: self.video.clone(),
            name: "generated click-only input".into(),
            cursor: Some(self.log.clone()),
            info: MediaInfo {
                duration: Time::from_millis(200),
                container: "generated".into(),
                video: vec![VideoStreamInfo {
                    index: 3,
                    width: 32,
                    height: 32,
                    frame_rate: Some(ct_model::FrameRate::FPS_30),
                    codec: "fixture".into(),
                    pixel_format: "rgba".into(),
                    rotation: 0,
                    bit_rate: None,
                    title: Some(ct_model::media::stream_title::SCREEN.into()),
                }],
                audio: Vec::new(),
                file_size: 30,
                is_still_image: false,
            },
            provenance: None,
        });
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_millis(100),
            ClipSource::Media {
                media: MediaId(7),
                video_stream: Some(3),
                audio_stream: None,
            },
            Time::ZERO,
            Some(Time::from_millis(200)),
        );
        clip.cursor.click_sound = Some(ct_model::cursor_effects::ClickSound { volume: 0.5 });
        project.timeline.insert_clip(0, clip).unwrap();
        project
    }
}
impl Drop for Files {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.log);
        let _ = std::fs::remove_file(&self.video);
        let _ = std::fs::remove_dir(&self.directory);
    }
}

fn line(ms: i64, button: MouseButton) -> String {
    format!(
        "{{\"kind\":\"click\",\"t\":{},\"button\":\"{button:?}\",\"down\":true}}\n",
        Time::from_millis(ms).ticks()
    )
}

fn render(project: Arc<Project>, frames: usize, checked: bool) -> Vec<f32> {
    let mut out = vec![9.0; frames * 2];
    if checked {
        let mut mixer = CheckedMixer::new(project).unwrap();
        for from in (0..frames).step_by(137) {
            let end = (from + 137).min(frames);
            mixer
                .render_interruptible(from as u64, &mut out[from * 2..end * 2], || false)
                .unwrap();
        }
        assert_eq!(mixer.position(), frames as u64);
    } else {
        let mut mixer = OfflineMixer::new(project, RATE);
        for from in (0..frames).step_by(137) {
            let end = (from + 137).min(frames);
            mixer.render(
                Time::from_samples(from as i64, RATE),
                &mut out[from * 2..end * 2],
            );
        }
    }
    out
}

#[test]
fn checked_click_clocks_pcm_and_split_continuations_match_normal_synthesis() {
    let log = [
        line(10, MouseButton::Left),
        line(50, MouseButton::Right),
        line(90, MouseButton::Middle),
    ]
    .concat();
    let files = Files::new(log.as_bytes());
    let mut project = files.project();
    let clip = &mut project.timeline.tracks[0].clips[0];
    clip.start = Time::from_millis(20);
    clip.source_in = Time::from_millis(10);
    clip.duration = Time::from_millis(50);
    clip.speed = Speed::from_ppm(2_000_000);
    clip.audio.pitch = 12.0; // synthetic clicks bypass source pitch processing
    clip.audio.volume.value = 0.75;
    project.timeline.tracks[0].volume = 0.8;
    let mut audio = ClickAudio::default();
    audio
        .prepare_checked(&project, &RenderControl::never())
        .unwrap();
    assert_eq!(
        audio
            .events
            .iter()
            .map(|event| event.at)
            .collect::<Vec<_>>(),
        [20, 40, 60].map(Time::from_millis)
    );
    let mut expected = vec![0.0; 4800 * 2];
    audio
        .mix_checked(0, RATE, &mut expected, &RenderControl::never())
        .unwrap();
    // A literal first event uses the normal output-clock waveform, with no speed
    // or pitch scaling. At 21 ms, age=1 ms and gain=.5*.8*.75=.3.
    let literal = waveform(0.001, MouseButton::Left) * (0.5_f32 * (0.8_f32 * 0.75_f32));
    assert_eq!(expected[1008 * 2], literal);
    assert_eq!(expected[959 * 2], 0.0);
    let project = Arc::new(project);
    assert_eq!(
        render(project.clone(), 4800, true),
        render(project.clone(), 4800, false)
    );
    let before_split = render(project.clone(), 4800, true);
    let mut split = (*project).clone();
    let id = split.timeline.tracks[0].clips[0].id;
    split.timeline.split(&[id], Time::from_millis(30)).unwrap();
    assert_eq!(render(Arc::new(split), 4800, true), before_split);

    let mut nested = (*project).clone();
    let children = std::mem::take(&mut nested.timeline);
    nested.timeline = Timeline::with_tracks(1);
    let mut wrapper = Clip::new(
        Time::from_millis(10),
        Time::from_millis(40),
        ClipSource::Group(Box::new(Group::new(children))),
        Time::from_millis(10),
        Some(Time::from_millis(100)),
    );
    wrapper.speed = Speed::from_ppm(2_000_000);
    wrapper.audio.volume.value = 0.5;
    nested.timeline.insert_clip(0, wrapper).unwrap();
    let mut audio = ClickAudio::default();
    audio
        .prepare_checked(&nested, &RenderControl::never())
        .unwrap();
    assert_eq!(
        audio
            .events
            .iter()
            .map(|event| event.at)
            .collect::<Vec<_>>(),
        [15, 25, 35].map(Time::from_millis)
    );
    let nested = Arc::new(nested);
    assert_eq!(
        render(nested.clone(), 4800, true),
        render(nested.clone(), 4800, false)
    );
    // Finite scalar gain may exceed the sample bound before another routed
    // volume attenuates it. Bound actual waveform/mix samples, not that scalar.
    let mut attenuated = (*nested).clone();
    attenuated.timeline.tracks[0].volume = 16.0;
    let wrapper = &mut attenuated.timeline.tracks[0].clips[0];
    wrapper.audio.volume.value = 16.0;
    let ClipSource::Group(group) = &mut wrapper.source else {
        unreachable!()
    };
    group.timeline.tracks[0].volume = 0.001;
    group.timeline.tracks[0].clips[0].audio.volume.value = 0.5;
    let attenuated = Arc::new(attenuated);
    assert_eq!(
        render(attenuated.clone(), 4800, true),
        render(attenuated, 4800, false)
    );
    let mut muted = (*nested).clone();
    muted.timeline.tracks[0].muted = true;
    assert!(
        render(Arc::new(muted), 4800, true)
            .iter()
            .all(|sample| *sample == 0.0)
    );
}

#[test]
fn click_only_empty_logs_are_known_silence_and_source_metadata_reaches_composition() {
    use crate::silence_analysis::{Limits, composition};
    let files = Files::new(b"");
    let project = Arc::new(files.project());
    assert_eq!(composition::audio_media(&project).unwrap(), [MediaId(7)]);
    assert!(
        render(project.clone(), 4800, true)
            .iter()
            .all(|sample| *sample == 0.0)
    );
    let request = composition::Request {
        project,
        settings: ct_audio::silence::SilenceSettings {
            threshold_db: -40.0,
            window_frames: 4,
            minimum_frames: 4,
            keep_start_frames: 1,
            keep_end_frames: 1,
        },
        limits: Limits {
            max_frames: 4800,
            max_candidates: 16,
        },
    };
    let report = composition::analyze(&request, &|| false).unwrap();
    assert_eq!(report.rendered_frames, 4800);
    assert_eq!(report.source_files.len(), 2);
    assert!(
        report
            .source_files
            .iter()
            .any(|source| source.path == files.video)
    );
    let log = report
        .source_files
        .iter()
        .find(|source| source.path == files.log)
        .unwrap();
    assert!(log.current());
    std::fs::write(&files.log, line(10, MouseButton::Left)).unwrap();
    assert!(!log.current());
}

#[test]
fn invalid_missing_changed_logs_and_cancel_never_publish_provisional_output_or_reuse_a_job() {
    let files = Files::new(line(10, MouseButton::Left).as_bytes());
    for bytes in [
        b"{\"kind\":\"click\"".as_slice(),
        &[0xff],
        b"{\"kind\":\"click\",\"t\":-1,\"button\":\"Left\",\"down\":true}",
        b"\n",
    ] {
        std::fs::write(&files.log, bytes).unwrap();
        let mut mixer = CheckedMixer::new(Arc::new(files.project())).unwrap();
        let mut out = [9.0; 960];
        assert!(matches!(
            mixer.render_interruptible(0, &mut out, || false),
            Err(Error::Source(_))
        ));
        assert_eq!(out, [0.0; 960]);
        assert_eq!(mixer.position(), 0);
        std::fs::write(&files.log, line(10, MouseButton::Left)).unwrap();
        assert!(mixer.render_interruptible(0, &mut out, || false).is_err());
    }
    std::fs::remove_file(&files.log).unwrap();
    let mut missing = CheckedMixer::new(Arc::new(files.project())).unwrap();
    let mut out = [9.0; 960];
    assert!(matches!(
        missing.render_interruptible(0, &mut out, || false),
        Err(Error::Source(_))
    ));
    assert_eq!(out, [0.0; 960]);
    std::fs::write(&files.log, line(10, MouseButton::Left)).unwrap();
    let mut changed = CheckedMixer::new(Arc::new(files.project())).unwrap();
    changed.render_interruptible(0, &mut out, || false).unwrap();
    std::fs::OpenOptions::new()
        .append(true)
        .open(&files.log)
        .unwrap()
        .write_all(line(20, MouseButton::Right).as_bytes())
        .unwrap();
    out.fill(9.0);
    assert!(matches!(
        changed.render_interruptible(480, &mut out, || false),
        Err(Error::Source(_))
    ));
    assert_eq!(changed.position(), 480);
    assert_eq!(out, [0.0; 960]);
    let mut cancelled = CheckedMixer::new(Arc::new(files.project())).unwrap();
    assert_eq!(
        cancelled.render_interruptible(0, &mut out, || true),
        Err(Error::Interrupted)
    );
    assert_eq!(
        cancelled.render_interruptible(0, &mut out, || false),
        Err(Error::Interrupted)
    );
    assert!(
        render(Arc::new(files.project()), 4800, true)
            .iter()
            .any(|sample| *sample != 0.0)
    );
}

#[test]
fn strict_click_work_and_numeric_limits_refuse_before_normal_collection_or_synthesis() {
    let oversized = vec![b' '; MAX_BYTES + 1];
    let files = Files::new(&oversized);
    drop(oversized);
    let mut bytes = 0;
    assert!(matches!(
        read_log(&files.log, &mut bytes, &mut 0, &RenderControl::never()),
        Err(Error::Unsupported("click feedback byte limit"))
    ));
    let event = line(0, MouseButton::Left);
    std::fs::write(&files.log, event.repeat(MAX_EVENTS + 1)).unwrap();
    assert!(matches!(
        read_log(&files.log, &mut 0, &mut 0, &RenderControl::never()),
        Err(Error::Unsupported("click feedback retained-event limit"))
    ));
    std::fs::write(&files.log, event.repeat(MAX_EVENTS)).unwrap();
    let mut copies = files.project();
    copies.timeline.add_track(1);
    let duplicate = copies.timeline.tracks[0].clips[0].clone();
    copies.timeline.insert_clip(1, duplicate).unwrap();
    assert!(matches!(
        ClickAudio::default().prepare_checked(&copies, &RenderControl::never()),
        Err(Error::Unsupported("click feedback output-occurrence limit"))
    ));
    let polls = Cell::new(0);
    let interrupt = || {
        polls.set(polls.get() + 1);
        polls.get() >= 3
    };
    assert!(matches!(
        read_log(&files.log, &mut 0, &mut 0, &RenderControl::new(&interrupt)),
        Err(Error::Interrupted)
    ));
    assert_eq!(polls.get(), 3);
    for volume in [f32::NAN, f32::INFINITY, -0.1, 2.01] {
        let mut project = files.project();
        project.timeline.tracks[0].clips[0]
            .cursor
            .click_sound
            .as_mut()
            .unwrap()
            .volume = volume;
        assert!(matches!(
            CheckedMixer::new(Arc::new(project)),
            Err(Error::Unsupported(_))
        ));
    }
    let mut overflow = files.project();
    overflow.timeline.tracks[0].clips[0].start = Time::MAX;
    assert!(matches!(
        CheckedMixer::new(Arc::new(overflow)),
        Err(Error::Unsupported(_))
    ));
    let mut wrong_stream = files.project();
    let ClipSource::Media { video_stream, .. } =
        &mut wrong_stream.timeline.tracks[0].clips[0].source
    else {
        unreachable!()
    };
    *video_stream = Some(4);
    assert!(matches!(
        CheckedMixer::new(Arc::new(wrong_stream)),
        Err(Error::Unsupported(_))
    ));
    let mut no_log = files.project();
    no_log.media[0].cursor = None;
    assert!(matches!(
        CheckedMixer::new(Arc::new(no_log)),
        Err(Error::Unsupported(_))
    ));
}
