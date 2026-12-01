//! Actual stream-choice transaction followed by literal native audio/cue routes.
//! The held speech worker is injected; native recognition is a separate opt-in UI case.
use super::*;
use crate::{actions::Action, media_library::EntryStatus, p4_joint_stream as joint};
use ct_engine::transcription::{RawSegment, admit_segments, read_audio};
use std::time::{Duration, Instant};

#[path = "stream_choice/audio.rs"]
mod audio;

const START: Time = Time(2_116_800_000);
const SOURCE_IN: Time = Time(352_800_000);
const SOURCE_END: Time = Time(2_822_400_000);

struct Chosen {
    app: EditorApp,
    ctx: Context,
    input: joint::Fixture,
    device: ct_audio::ManualDevice,
    source_bytes: Vec<u8>,
    clip: ct_model::ClipId,
}

impl Chosen {
    fn new(speed: u32) -> Self {
        let input = joint::Fixture::new();
        let source = input.source();
        let source_bytes = std::fs::read(&source).unwrap();
        let info = ct_media::probe(&source).unwrap();
        assert_eq!(info.video[0].index, 0);
        assert_eq!(
            info.audio.iter().map(|s| s.index).collect::<Vec<_>>(),
            [1, 2]
        );
        assert!(
            info.audio
                .iter()
                .all(|s| s.channels == 1 && s.sample_rate == 16_000)
        );
        let mut project = Project::default();
        project.settings.sample_rate = 16_000;
        project.settings.frame_rate = ct_model::FrameRate::new(25, 1);
        project.settings.canvas = [320, 180];
        project.media.push(MediaItem {
            id: MediaId(1),
            name: "Generated A/B joint source".into(),
            path: source,
            cursor: None,
            info,
            provenance: None,
        });
        let mut clip = Clip::new(
            START,
            Time(2_116_800_000 / i64::from(speed)),
            ClipSource::Media {
                media: MediaId(1),
                video_stream: Some(0),
                audio_stream: Some(1),
            },
            SOURCE_IN,
            Some(SOURCE_END),
        );
        clip.speed = ct_model::Speed::from_factor(f64::from(speed));
        clip.audio.keep_pitch = false;
        clip.name = Some("Preserve explicit video name".into());
        let clip = project.timeline.insert_clip(0, clip).unwrap();
        project.timeline.captions = CaptionTrack::parse(
            "\u{feff}WEBVTT\r\n\r\nNOTE original bytes\r\n\r\nmanual-id\r\n00:00:00.100 --> 00:00:00.900 align:start\r\nManual <tag>\r\n\r\n",
            CaptionFormat::WebVtt,
        )
        .unwrap();
        let manual = &mut project.timeline.captions.cues[0];
        manual.id = CaptionId(u64::MAX);
        manual.fade = CaptionFade::with_durations(
            manual.end - manual.start,
            Time::from_millis(100),
            Time::from_millis(200),
        );
        manual.style.text.bold = true;
        let ctx = Context::default();
        let (output, sink, mut device) = ct_audio::manual_output(16_000);
        let mut app =
            EditorApp::new_with_audio(&ctx, crate::app::tests::settings(), None, None, || {
                Some((output, sink))
            });
        audio::wait_full(&mut device);
        let previous_clear = device.cleared_at();
        app.doc = crate::document::Document::new(project, None);
        app.media.reset_for(app.doc.root_project());
        let deadline = Instant::now() + Duration::from_secs(15);
        while app.media.is_busy() || app.media.is_settling() {
            app.media.poll(&ctx);
            assert!(Instant::now() < deadline, "generated source did not settle");
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(
            app.media.get(MediaId(1)).unwrap().status,
            EntryStatus::Ready
        );
        app.set_selection(vec![clip]);
        app.state.playhead = Time::ZERO;
        app.state.timeline.range = Some((Time(101), Time(1_000_101)));
        app.edit("Earlier named-track history", |p| {
            p.timeline.tracks[0].name = Some("Retain existing history".into());
            Ok(())
        })
        .unwrap();
        let model = input.path("held-worker-model.bin");
        let vad = input.path("held-worker-vad.bin");
        std::fs::write(&model, b"injected worker only").unwrap();
        std::fs::write(&vad, b"injected worker only").unwrap();
        assert!(configure(&mut app, model, vad));
        audio::paint(&mut app, &ctx);
        audio::wait_replaced(&mut device, previous_clear);
        Self {
            app,
            ctx,
            input,
            device,
            source_bytes,
            clip,
        }
    }

    fn protected(&self) {
        assert_eq!(
            std::fs::read(self.input.source()).unwrap(),
            self.source_bytes
        );
    }
}

fn literal_cues(speed: u32) -> Vec<Cue> {
    let times = if speed == 1 {
        [
            (2_469_600_000, 2_646_000_000),
            (3_175_200_000, 3_351_600_000),
        ]
    } else {
        [
            (2_293_200_000, 2_381_400_000),
            (2_646_000_000, 2_734_200_000),
        ]
    };
    times
        .into_iter()
        .zip(["B first", "B second"])
        .map(|((start, end), text)| Cue {
            start: Time(start),
            end: Time(end),
            text: text.into(),
        })
        .collect()
}

fn choice_and_routes(speed: u32) {
    let mut f = Chosen::new(speed);
    let a = read_audio(
        &f.input.source(),
        1,
        SOURCE_IN..Time(2_469_600_000),
        &|| false,
    )
    .unwrap();
    assert_eq!(a.pcm16, joint::pcm_a()[8_000..56_000]);
    let before = history(&f.app);
    let selection = f.app.state.selection.clone();
    let playhead = f.app.state.playhead;
    let range = f.app.state.timeline.range;
    let settings = f.app.settings.clone();
    let old_clear = f.device.cleared_at();
    let request = crate::ui::audio_stream::Request::capture(&f.app).unwrap();
    assert!(
        request.execute(&mut f.app, 2),
        "ACTUAL_AUDIO_STREAM_CHOICE_MUST_COMMIT"
    );
    let mut expected = before.project.clone();
    let at = expected.timeline.find(f.clip).unwrap();
    let ClipSource::Media { audio_stream, .. } =
        &mut expected.timeline.tracks[at.track].clips[at.index].source
    else {
        panic!()
    };
    *audio_stream = Some(2);
    assert_eq!(
        f.app.root_project(),
        &expected,
        "choice changes only the selected audio binding"
    );
    assert_ne!(f.app.doc.editor.undo_id(), before.undo);
    assert_eq!(f.app.state.selection, selection);
    assert_eq!(f.app.state.playhead, playhead);
    assert_eq!(f.app.state.timeline.range, range);
    assert_eq!(f.app.settings, settings);
    let chosen = history(&f.app);
    let same = crate::ui::audio_stream::Request::capture(&f.app).unwrap();
    assert!(!same.execute(&mut f.app, 2));
    assert_eq!(history(&f.app), chosen, "same binding is a true no-op");

    // Exercise the real app revision synchronization, not a separately seeded player.
    audio::paint(&mut f.app, &f.ctx);
    audio::wait_replaced(&mut f.device, old_clear);
    let frames = if speed == 1 { 96_000 } else { 72_000 };
    let end = if speed == 1 {
        Time(4_233_600_000)
    } else {
        Time(3_175_200_000)
    };
    let played = audio::play(&mut f.app, &mut f.device, frames);
    let mixed = audio::offline(&expected, frames);
    let exported = audio::export_pcm(&expected, &f.input.path("chosen.wav"), end);
    for (name, samples) in [
        ("actual app player", played),
        ("offline mixer", mixed),
        ("float PCM export", exported),
    ] {
        audio::assert_b(&samples, speed, name);
    }
    audio::paused_picture(&mut f.app, &f.ctx, f.clip);

    let held = Arc::new(Held {
        status: Mutex::new(worker::Status::Preparing),
        finished: AtomicBool::new(false),
        cancelled: AtomicBool::new(false),
        retired: AtomicBool::new(false),
    });
    let backend = Arc::clone(&held);
    let mut mapped = None;
    assert!(start_with(&mut f.app, &f.ctx, |request, _| {
        assert_eq!(request.path, f.input.source());
        assert_eq!(
            request.stream, 2,
            "choice must reach the speech request as global2"
        );
        assert_eq!(request.crop, SOURCE_IN..Time(2_469_600_000));
        assert_eq!(request.clock.start, START);
        assert_eq!(request.clock.source_in, SOURCE_IN);
        assert_eq!(
            request.clock.duration,
            Time(2_116_800_000 / i64::from(speed))
        );
        assert_eq!(request.clock.speed_ppm, speed * 1_000_000);
        let b = read_audio(&request.path, request.stream, request.crop, &|| false).unwrap();
        assert_eq!(b.pcm16, joint::pcm_b()[8_000..56_000]);
        assert_ne!(b.pcm16, a.pcm16);
        assert_eq!(b.frames, 48_000);
        assert_eq!(b.origin, SOURCE_IN);
        assert_eq!(b.source_frames, 8_000..56_000);
        let cues = admit_segments(
            &[
                RawSegment {
                    start_sample: 8_000,
                    end_sample: 12_000,
                    text: "B first".into(),
                },
                RawSegment {
                    start_sample: 24_000,
                    end_sample: 28_000,
                    text: "B second".into(),
                },
            ],
            &b,
            request.clock,
        )
        .unwrap();
        assert_eq!(cues, literal_cues(speed));
        mapped = Some(cues);
        Ok(Box::new(Fake(backend)))
    }));
    ready(&mut f.app, &f.ctx, &held, mapped.unwrap());
    assert!(held.retired.load(Ordering::SeqCst));
    assert_eq!(
        history(&f.app),
        chosen,
        "generation/review has no model/history effect"
    );
    assert!(apply(&mut f.app, &f.ctx));
    let mut applied = expected.clone();
    for cue in literal_cues(speed) {
        applied.timeline.captions.add(cue.start, cue.end, cue.text);
    }
    assert_eq!(f.app.root_project(), &applied);
    assert_eq!(
        f.app.project().timeline.captions.cue(CaptionId(u64::MAX)),
        before.project.timeline.captions.cue(CaptionId(u64::MAX))
    );
    f.app.execute(&f.ctx, Action::Undo);
    assert_eq!(
        f.app.root_project(),
        &expected,
        "one Undo removes generated cues only"
    );
    assert_eq!(f.app.doc.editor.undo_id(), chosen.undo);
    f.app.execute(&f.ctx, Action::Undo);
    assert_eq!(
        f.app.root_project(),
        &before.project,
        "next Undo restores original stream only"
    );
    assert_eq!(f.app.doc.editor.undo_id(), before.undo);
    f.app.execute(&f.ctx, Action::Redo);
    assert_eq!(f.app.root_project(), &expected);
    f.app.execute(&f.ctx, Action::Redo);
    assert_eq!(f.app.root_project(), &applied);
    assert_eq!(f.app.state.selection, selection);
    assert_eq!(f.app.state.playhead, playhead);
    assert_eq!(f.app.state.timeline.range, range);
    assert_eq!(f.app.settings, settings);
    f.protected();
}

#[test]
fn actual_audio_choice_routes_every_normal_sample_request_cue_and_two_distinct_undos() {
    if crate::isolated_ui_test::run() {
        return;
    }
    choice_and_routes(1);
}

#[test]
fn actual_audio_choice_routes_double_speed_interiors_and_exact_cue_clock() {
    if crate::isolated_ui_test::run() {
        return;
    }
    choice_and_routes(2);
}
