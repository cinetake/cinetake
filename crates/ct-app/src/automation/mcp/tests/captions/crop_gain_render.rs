//! One crop/audio-envelope batch reaches the ordinary renderer and mixer.
use super::focus_root::exchange;
use super::*;
use crate::automation::protocol::{Edit, I64, TransitionEasing};
use ct_model::{
    Animatable, Clip, ClipSource, MediaId, MediaItem, Project, Speed, animation::Easing,
};
use std::{path::Path, sync::Arc};

const RATE: u32 = 16000;
fn source(path: &Path) -> Vec<u8> {
    // Three seconds of literal stereo f32. No device, sidecar or user input.
    let size = RATE * 3 * 8;
    let mut b = Vec::with_capacity(44 + size as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + size).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16_u32.to_le_bytes());
    b.extend_from_slice(&3_u16.to_le_bytes());
    b.extend_from_slice(&2_u16.to_le_bytes());
    b.extend_from_slice(&RATE.to_le_bytes());
    b.extend_from_slice(&(RATE * 8).to_le_bytes());
    b.extend_from_slice(&8_u16.to_le_bytes());
    b.extend_from_slice(&32_u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&size.to_le_bytes());
    for _ in 0..RATE * 3 {
        b.extend_from_slice(&0.125_f32.to_le_bytes());
        b.extend_from_slice(&(-0.25_f32).to_le_bytes());
    }
    std::fs::write(path, &b).unwrap();
    b
}
fn samples(p: &Project, animated: bool) {
    let mut mixer = ct_engine::mixer::OfflineMixer::new(Arc::new(p.clone()), RATE);
    let mut out = vec![0.; RATE as usize * 2];
    mixer.render(Time::ZERO, &mut out);
    for n in [4000, 8000, 12000] {
        let gain = if animated { n as f32 / RATE as f32 } else { 1. };
        for (channel, value) in [0.125, -0.25].into_iter().enumerate() {
            assert!(
                (out[n * 2 + channel] - value * gain).abs() < 1e-6,
                "literal envelope frame{n} channel{channel}: {}",
                out[n * 2 + channel]
            );
        }
    }
}
fn frame(p: &Project) {
    let t = Time::from_millis(500);
    assert_eq!(
        p.timeline.tracks[0].clips[0].transform.crop.at(t),
        [0.125, 0., 0., 0.]
    );
    let mut constant = p.clone();
    constant.timeline.tracks[0].clips[0].transform.crop = Animatable::constant([0.125, 0., 0., 0.]);
    let actual = ct_engine::export::render_frame(p, t, [64, 48], None).unwrap();
    let reference = ct_engine::export::render_frame(&constant, t, [64, 48], None).unwrap();
    assert_eq!(
        actual, reference,
        "animated crop uses ordinary frame renderer"
    );
}
#[test]
fn actual_mcp_crop_gain_keys_joint_renderer_mixer_trim_speed_one_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let path = f.path("literal-three-seconds-stereo.wav");
    let bytes = source(&path);
    let info = ct_media::probe(&path).unwrap();
    assert_eq!(info.audio.len(), 1);
    assert_eq!(info.audio[0].index, 0);
    assert_eq!(info.duration, Time::from_millis(3000));
    let mut project = f.app.root_project().clone();
    project.settings.canvas = [64, 48];
    project.timeline.tracks[0].clips[0].duration = Time::from_millis(1000);
    project.timeline.tracks[0].clips[0].source = ClipSource::Color([255, 0, 0, 255]);
    project.media.push(MediaItem {
        id: MediaId(71),
        path: path.clone(),
        name: "Literal stereo".into(),
        info,
        cursor: None,
        provenance: None,
    });
    project.timeline.add_track(1);
    let mut audio = Clip::new(
        Time::ZERO,
        Time::from_millis(1000),
        ClipSource::Media {
            media: MediaId(71),
            video_stream: None,
            audio_stream: Some(0),
        },
        Time::from_millis(1000),
        Some(Time::from_millis(3000)),
    );
    audio.speed = Speed::from_factor(2.);
    audio.audio.keep_pitch = false;
    let audio_id = project.timeline.insert_clip(1, audio).unwrap();
    f.app
        .doc
        .editor
        .apply_untracked(|current| *current = project);
    let original = f.app.root_project().clone();
    let settings = f.app.settings.clone();
    let id = U64(f.clip.0);
    let (pipe, token) = f.credentials();
    let (send, input) = mpsc::sync_channel(1);
    let (output, replies) = mpsc::channel();
    let (done, completion) = mpsc::channel();
    f.own_worker(thread::spawn(move || {
        let result = (|| -> io::Result<()> {
            let mut client = Client::connect(&pipe, &token)?;
            serve(
                Input {
                    lines: input,
                    current: Cursor::new(Vec::new()),
                },
                Output {
                    line: Vec::new(),
                    replies: output,
                },
                |r| client.exchange(r),
            )
        })();
        let _ = done.send(result);
    }));
    send.send(lines(&ready())).unwrap();
    assert_eq!(
        answer(&mut f, &replies)["result"]["protocolVersion"],
        MCP_VERSION
    );
    let mut first = request(1);
    first.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 64,
    };
    let Outcome::Inspection(initial) = exchange(&mut f, &send, &replies, &first).result.unwrap()
    else {
        panic!("joint initial ref")
    };
    let time = I64(Time::from_millis(1000).ticks());
    let mut change = request(2);
    change.document = Some(initial.document);
    change.command = Command::EditBatch {
        operations: vec![
            Edit::UpsertClipCropKey {
                clip: id,
                time: I64(0),
                left_ppm: U64(0),
                top_ppm: U64(0),
                right_ppm: U64(0),
                bottom_ppm: U64(0),
            },
            Edit::UpsertClipCropKey {
                clip: id,
                time,
                left_ppm: U64(250000),
                top_ppm: U64(0),
                right_ppm: U64(0),
                bottom_ppm: U64(0),
            },
            Edit::SetClipCropKeyEasing {
                clip: id,
                time: I64(0),
                easing: TransitionEasing::Linear,
            },
            Edit::UpsertClipGainKey {
                clip: U64(audio_id.0),
                time: I64(0),
                gain_ppm: U64(0),
            },
            Edit::UpsertClipGainKey {
                clip: U64(audio_id.0),
                time,
                gain_ppm: U64(1000000),
            },
            Edit::SetClipGainKeyEasing {
                clip: U64(audio_id.0),
                time: I64(0),
                easing: TransitionEasing::Linear,
            },
        ],
    };
    let receipt = exchange(&mut f, &send, &replies, &change);
    let Outcome::Edited {
        document,
        changed: true,
        ref operations,
    } = receipt.result.clone().unwrap()
    else {
        panic!("joint edit")
    };
    assert_eq!(operations.len(), 6);
    let mut expected = original.clone();
    let crop = &mut expected.timeline.tracks[0].clips[0].transform.crop;
    crop.set_at(Time::ZERO, [0.; 4], true);
    crop.set_at(Time::from_millis(1000), [0.25, 0., 0., 0.], true);
    crop.keyframes[0].easing = Easing::Linear;
    let gain = &mut expected.timeline.tracks[1].clips[0].audio.volume;
    gain.set_at(Time::ZERO, 0., true);
    gain.set_at(Time::from_millis(1000), 1., true);
    gain.keyframes[0].easing = Easing::Linear;
    assert_eq!(f.app.root_project(), &expected);
    frame(&expected);
    samples(&expected, true);
    let mut undo = request(3);
    undo.document = Some(document);
    undo.command = Command::Undo {};
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("joint Undo")
    };
    assert_eq!(f.app.root_project(), &original);
    samples(&original, false);
    let history = (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
    );
    assert_eq!(exchange(&mut f, &send, &replies, &change), receipt);
    assert_eq!(f.app.root_project(), &original);
    assert_eq!(
        history,
        (
            f.app.doc.editor.revision(),
            f.app.doc.editor.undo_id(),
            f.app.doc.editor.redo_id()
        )
    );
    let mut redo = request(4);
    redo.document = Some(document);
    redo.command = Command::Redo {};
    assert!(matches!(
        exchange(&mut f, &send, &replies, &redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    let saved = f.path("crop-gain-curves.ctproj");
    f.app.doc.save_as(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &expected);
    frame(reopened.root_project());
    samples(reopened.root_project(), true);
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    assert_eq!(f.app.settings, settings);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
