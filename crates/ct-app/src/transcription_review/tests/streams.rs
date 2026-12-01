//! Actual Open/controller/append diagnostics for already-bound global audio streams.
//! Recognition is explicitly injected; this does not establish native inference.
use super::*;
use crate::{actions::Action, app::Pending, media_library::EntryStatus};
use ct_engine::transcription::{RawSegment, admit_segments, read_audio};
use std::time::{Duration, Instant};

use crate::p4_joint_stream as joint;

struct Opened {
    app: EditorApp,
    ctx: Context,
    input: joint::Fixture,
    source_bytes: Vec<u8>,
    saved: PathBuf,
    saved_bytes: Vec<u8>,
    clip: ct_model::ClipId,
}

impl Opened {
    fn new() -> Self {
        let input = joint::Fixture::new();
        let source = input.source();
        let source_bytes = std::fs::read(&source).unwrap();
        let info = ct_media::probe(&source).unwrap();
        assert_eq!(info.video.len(), 1);
        assert_eq!(info.video[0].index, 0);
        assert_eq!(
            info.audio.iter().map(|a| a.index).collect::<Vec<_>>(),
            [1, 2]
        );
        assert!(info.audio.iter().all(|a| a.channels == 1));
        let mut project = Project::default();
        project.timeline = ct_model::Timeline::with_tracks(1);
        project.media.push(MediaItem {
            id: MediaId(1),
            name: "Owned joint-start source".into(),
            path: source,
            cursor: None,
            info,
            provenance: None,
        });
        let mut clip = Clip::new(
            Time(2_116_800_000),
            Time(1_058_400_000),
            ClipSource::Media {
                media: MediaId(1),
                video_stream: Some(0),
                audio_stream: Some(2),
            },
            Time(352_800_000),
            Some(Time(2_822_400_000)),
        );
        clip.speed = ct_model::Speed::from_ppm(2_000_000);
        let clip = project.timeline.insert_clip(0, clip).unwrap();
        project.timeline.captions = CaptionTrack::parse(
            "\u{feff}WEBVTT\r\n\r\nNOTE original payload\r\n\r\nmanual-id\r\n00:00:00.100 --> 00:00:00.900 align:start\r\nManual literal <tag>\r\n\r\n",
            CaptionFormat::WebVtt,
        ).unwrap();
        let manual = &mut project.timeline.captions.cues[0];
        manual.id = CaptionId(u64::MAX);
        manual.fade = CaptionFade::with_durations(
            manual.end - manual.start,
            Time::from_millis(100),
            Time::from_millis(200),
        );
        manual.style.text.bold = true;
        let saved = input.path("bound-second-stream.ctproj");
        project.save(&saved).unwrap();
        let saved_bytes = std::fs::read(&saved).unwrap();
        let expected = Project::load(&saved).unwrap();
        assert_eq!(
            expected, project,
            "valid generated JSON must preserve the bound global index"
        );
        let ctx = Context::default();
        let mut app =
            EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
        let old_owner = app.doc.instance_id();
        app.request(Pending::Open(Some(saved.clone())));
        assert_ne!(
            app.doc.instance_id(),
            old_owner,
            "actual Open must replace the clean document"
        );
        assert_eq!(app.doc.path.as_ref(), Some(&saved));
        assert_eq!(app.root_project(), &expected);
        assert!(app.state.pending.is_none());
        settle(&mut app, &ctx);
        assert_eq!(
            app.media.get(MediaId(1)).unwrap().status,
            EntryStatus::Ready
        );
        assert_eq!(
            app.media.get(MediaId(1)).unwrap().info.as_ref(),
            Some(&app.project().media[0].info)
        );
        app.set_selection(vec![clip]);
        app.state.playhead = Time(2_300_000_017);
        app.state.timeline.range = Some((Time(101), Time(1_000_101)));
        app.edit("Existing source history", |p| {
            p.timeline.tracks[0].name = Some("Existing named track".into());
            Ok(())
        })
        .unwrap();
        assert!(app.doc.editor.can_undo());
        let model = input.path("mock-worker-model.bin");
        let vad = input.path("mock-worker-vad.bin");
        std::fs::write(&model, b"injected worker only, no native model").unwrap();
        std::fs::write(&vad, b"injected worker only, no native VAD").unwrap();
        assert!(configure(&mut app, model, vad));
        Self {
            app,
            ctx,
            input,
            source_bytes,
            saved,
            saved_bytes,
            clip,
        }
    }

    fn protected(&self) {
        assert_eq!(
            std::fs::read(self.input.source()).unwrap(),
            self.source_bytes
        );
        assert_eq!(std::fs::read(&self.saved).unwrap(), self.saved_bytes);
    }

    fn held(&mut self) -> (Arc<Held>, Vec<Cue>) {
        let held = Arc::new(Held {
            status: Mutex::new(worker::Status::Preparing),
            finished: AtomicBool::new(false),
            cancelled: AtomicBool::new(false),
            retired: AtomicBool::new(false),
        });
        let backend = Arc::clone(&held);
        let source = self.input.source();
        let mut mapped = None;
        assert!(
            start_with(&mut self.app, &self.ctx, |request, _| {
                assert_eq!(request.path, source);
                assert_eq!(
                    request.stream, 2,
                    "P4_REQUEST_MUST_KEEP_BOUND_GLOBAL_AUDIO_TWO"
                );
                assert_eq!(request.crop, Time(352_800_000)..Time(2_469_600_000));
                assert_eq!(request.clock.start, Time(2_116_800_000));
                assert_eq!(request.clock.source_in, Time(352_800_000));
                assert_eq!(request.clock.duration, Time(1_058_400_000));
                assert_eq!(request.clock.speed_ppm, 2_000_000);
                let audio =
                    read_audio(&request.path, request.stream, request.crop, &|| false).unwrap();
                assert_eq!(audio.frames, 48_000);
                assert_eq!(audio.origin, Time(352_800_000));
                assert_eq!(audio.source_frames, 8_000..56_000);
                assert_eq!(audio.pcm16, joint::pcm_b()[8_000..56_000]);
                let segments = vec![
                    RawSegment {
                        start_sample: 8_000,
                        end_sample: 12_000,
                        text: "Stream B first".into(),
                    },
                    RawSegment {
                        start_sample: 24_000,
                        end_sample: 28_000,
                        text: "Stream B second".into(),
                    },
                ];
                let cues = admit_segments(&segments, &audio, request.clock).unwrap();
                assert_eq!(
                    cues,
                    literal_cues(),
                    "P4_APP_CUES_MUST_KEEP_LITERAL_SELECTED_STREAM_CLOCK"
                );
                mapped = Some(cues);
                Ok(Box::new(Fake(backend)))
            }),
            "P4_BOUND_VIDEO_GLOBAL_TWO_MUST_REACH_START"
        );
        (held, mapped.unwrap())
    }
}

fn settle(app: &mut EditorApp, ctx: &Context) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while app.media.is_busy() || app.media.is_settling() {
        app.media.poll(ctx);
        assert!(
            Instant::now() < deadline,
            "generated media must settle before eligibility assertions"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn literal_cues() -> Vec<Cue> {
    vec![
        Cue {
            start: Time(2_293_200_000),
            end: Time(2_381_400_000),
            text: "Stream B first".into(),
        },
        Cue {
            start: Time(2_646_000_000),
            end: Time(2_734_200_000),
            text: "Stream B second".into(),
        },
    ]
}

#[test]
fn actual_open_video_bound_second_global_audio_reaches_start_and_exact_one_undo_append() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Opened::new();
    let before = history(&f.app);
    let selection = f.app.state.selection.clone();
    let playhead = f.app.state.playhead;
    let range = f.app.state.timeline.range;
    let settings = f.app.settings.clone();
    f.protected();
    assert!(
        can_start(&f.app),
        "P4_BOUND_VIDEO_GLOBAL_TWO_START_ROUTE_MISSING"
    );
    let (held, cues) = f.held();
    ready(&mut f.app, &f.ctx, &held, cues);
    assert!(held.retired.load(Ordering::SeqCst));
    assert_eq!(history(&f.app), before);
    let apply_command = registered_generation_command("caption.generate.apply");
    assert!(apply_command.enabled(&f.app));
    apply_command.execute(&mut f.app, &f.ctx);
    let mut expected = before.project.clone();
    for cue in literal_cues() {
        expected.timeline.captions.add(cue.start, cue.end, cue.text);
    }
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(
        f.app.project().timeline.captions.cue(CaptionId(u64::MAX)),
        before.project.timeline.captions.cue(CaptionId(u64::MAX))
    );
    assert_eq!(f.app.state.selection, selection);
    assert_eq!(f.app.state.playhead, playhead);
    assert_eq!(f.app.state.timeline.range, range);
    assert_eq!(f.app.settings, settings);
    let applied = f.app.doc.editor.undo_id();
    assert_ne!(applied, before.undo);
    assert!(!can_apply(&f.app));
    f.app.execute(&f.ctx, Action::Undo);
    assert_eq!(
        f.app.root_project(),
        &before.project,
        "one Undo removes all and only appended cues"
    );
    assert_eq!(f.app.doc.editor.undo_id(), before.undo);
    assert_eq!(f.app.doc.editor.redo_id(), applied);
    f.app.execute(&f.ctx, Action::Redo);
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(f.app.doc.editor.undo_id(), applied);
    f.protected();
}

#[test]
fn bound_stream_change_return_and_actual_reload_revoke_held_video_report() {
    if crate::isolated_ui_test::run() {
        return;
    }
    for reload in [false, true] {
        let mut f = Opened::new();
        let (held, cues) = f.held();
        if reload {
            f.app
                .media
                .reload_path(f.app.doc.root_project(), &f.input.source());
        } else {
            let selected = f.clip;
            f.app
                .edit("Switch bound global audio", |p| {
                    let at = p.timeline.find(selected).unwrap();
                    let clip = &mut p.timeline.tracks[at.track].clips[at.index];
                    let ClipSource::Media { audio_stream, .. } = &mut clip.source else {
                        panic!()
                    };
                    *audio_stream = Some(1);
                    Ok(())
                })
                .unwrap();
            f.app.execute(&f.ctx, Action::Undo);
            let ClipSource::Media { audio_stream, .. } =
                f.app.project().timeline.clip(selected).unwrap().source
            else {
                panic!()
            };
            assert_eq!(audio_stream, Some(2));
        }
        let after_change = history(&f.app);
        ready(&mut f.app, &f.ctx, &held, cues);
        assert_eq!(f.app.transcription_review.phase(), Phase::Stale);
        assert!(held.cancelled.load(Ordering::SeqCst));
        assert!(held.retired.load(Ordering::SeqCst));
        assert!(!can_apply(&f.app));
        assert!(!apply(&mut f.app, &f.ctx));
        assert_eq!(history(&f.app), after_change);
        f.protected();
    }
}

#[test]
fn selected_global_audio_metadata_controls_channels_and_bound_video_validity() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Opened::new();
    // These are explicit metadata-admission controls. The native fixture remains
    // mono; no six-channel decode or inference acceptance is claimed here.
    for (first_channels, selected_channels, video, audio, locked, accepted) in [
        (1, 1, Some(0), Some(99), false, false),
        (1, 1, Some(99), Some(2), false, false),
        (1, 1, Some(0), None, false, false),
        (1, 6, Some(0), Some(2), false, false),
        (1, 1, Some(0), Some(2), true, false),
        (6, 1, Some(0), Some(2), false, true),
        (1, 1, None, Some(2), false, true),
    ] {
        let id = f.clip;
        f.app.doc.editor.apply_untracked(|p| {
            p.media[0].info.audio[0].channels = first_channels;
            p.media[0].info.audio[1].channels = selected_channels;
            p.timeline.tracks[0].locked = locked;
            let at = p.timeline.find(id).unwrap();
            let clip = &mut p.timeline.tracks[at.track].clips[at.index];
            clip.source = ClipSource::Media {
                media: MediaId(1),
                video_stream: video,
                audio_stream: audio,
            };
        });
        f.app.media.reset_for(f.app.doc.root_project());
        settle(&mut f.app, &f.ctx);
        assert_eq!(
            f.app.media.get(MediaId(1)).unwrap().info.as_ref(),
            Some(&f.app.project().media[0].info)
        );
        assert_eq!(
            can_start(&f.app),
            accepted,
            "P4_SELECTED_METADATA_AUTHORITY first={first_channels}, selected={selected_channels}, video={video:?}, audio={audio:?}, locked={locked}"
        );
    }
    f.protected();
}
