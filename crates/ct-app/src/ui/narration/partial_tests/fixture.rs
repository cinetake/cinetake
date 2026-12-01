use super::super::*;
use crate::app::tests::{TestHarness, app};
use crate::media_library::EntryStatus;
use ct_capture::audio::{AudioBlock, AudioCaptureError, AudioHealth};
use ct_model::{Clip, ClipId, ClipSource, Group, MediaId, Speed, Timeline};
use std::time::Instant;

pub const ERROR: &str = "injected narration source failure";
pub const START: Time = Time::from_millis(750);
const RATE: u32 = 48_000;

pub struct Take {
    directory: tempfile::TempDir,
    pub path: PathBuf,
    sender: crossbeam_channel::Sender<AudioBlock>,
    health: AudioHealth,
    expected: Vec<f32>,
}

impl Take {
    pub fn begin(app: &mut EditorApp, with_audio: bool) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("Partial narration Ä.mka");
        let (sender, receiver) = crossbeam_channel::bounded(2);
        let health = AudioHealth::default();
        let clock = ct_capture::RecordingClock::start();
        clock.pause();
        let recorder = VoiceRecorder::from_blocks_with_health(
            receiver,
            RATE,
            clock.clone(),
            path.clone(),
            health.clone(),
        )
        .unwrap();
        app.state.playhead = START;
        begin(app, recorder);
        let mut expected = Vec::new();
        if with_audio {
            let received = Instant::now() + Duration::from_millis(10);
            let prefix = (clock.at(received).unwrap().to_samples(RATE) - 480).max(0);
            expected.resize(prefix as usize * 2, 0.0);
            let samples: Vec<_> = (0..480).flat_map(|_| [0.25, -0.125]).collect();
            expected.extend_from_slice(&samples);
            sender.send(AudioBlock { samples, received }).unwrap();
        }
        Self {
            directory,
            path,
            sender,
            health,
            expected,
        }
    }

    pub fn fail(&self) {
        self.health.report(AudioCaptureError::Device(ERROR.into()));
    }

    pub fn assert_partial(&self, app: &EditorApp) {
        let notice = app
            .state
            .notice
            .as_ref()
            .expect("source failure is visible");
        assert!(notice.is_error);
        assert_eq!(
            notice.text,
            ct_i18n::tr!(
                "recorder-failed-partial",
                error = AudioCaptureError::Device(ERROR.into()).to_string(),
                path = self.path.display().to_string(),
            )
        );
        assert_eq!(
            app.state.narration.pending.len(),
            1,
            "partial take is queued once"
        );
        assert_eq!(app.state.narration.pending[0].path, self.path);
        assert!(in_progress(app));
        assert!(app.state.narration.session.is_none());
        assert!(!app.player.is_muted());
        assert!(self.path.is_file());
        let info = ct_media::probe(&self.path).unwrap();
        assert!(info.video.is_empty());
        assert_eq!(info.audio.len(), 1);
        assert_eq!(info.audio[0].codec, "flac");
        let mut decoder = ct_media::AudioDecoder::open(&self.path, None, RATE, 2).unwrap();
        let mut actual = Vec::new();
        while let Some(block) = decoder.next_chunk().unwrap() {
            actual.extend(block.samples);
            assert!(actual.len() <= self.expected.len(), "unexpected extra PCM");
        }
        assert_eq!(
            actual, self.expected,
            "accepted partial PCM is finalized exactly"
        );
    }

    pub fn clean(self) {
        drop(self.sender);
        self.directory
            .close()
            .expect("close private generated narration fixture");
    }
}

pub fn nested_owner(app: &mut EditorApp) -> [ClipId; 2] {
    let owner = app
        .edit_root("Nested narration fixture", |project| {
            let mut child = Timeline::default();
            child.add_track(0);
            child.insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(4.0),
                    ClipSource::Color([32, 64, 96, 255]),
                    Time::ZERO,
                    None,
                ),
            )?;
            let mut middle = Timeline::default();
            middle.add_track(0);
            let mut wrapper = Clip::new(
                Time::from_seconds(2.0),
                Time::from_seconds(2.0),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_seconds(4.0)),
            );
            wrapper.speed = Speed::from_ppm(2_000_000);
            let inner = middle.insert_clip(0, wrapper)?;
            let outer = project.timeline.insert_clip(
                0,
                Clip::new(
                    Time::from_seconds(10.0),
                    Time::from_seconds(4.0),
                    ClipSource::Group(Box::new(Group::new(middle))),
                    Time::ZERO,
                    Some(Time::from_seconds(4.0)),
                ),
            )?;
            project
                .timeline
                .validate()
                .expect("valid nested source clocks");
            Ok([outer, inner])
        })
        .unwrap();
    crate::ui::groups::open(app, owner[0]);
    crate::ui::groups::open(app, owner[1]);
    assert_eq!(app.doc.editor.path(), &owner);
    owner
}

pub fn ready(harness: &mut TestHarness, path: &Path) -> MediaId {
    let ctx = harness.ctx.clone();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let app = app(harness);
        app.media.poll(&ctx);
        let entry = app
            .media
            .entries()
            .iter()
            .find(|entry| entry.path == path)
            .expect("partial take reached the real media queue");
        assert!(
            !matches!(entry.status, EntryStatus::Failed(_)),
            "{:?}",
            entry.status
        );
        if entry.status == EntryStatus::Ready && entry.waveform.is_some() && !app.media.is_busy() {
            return entry.id;
        }
        assert!(
            Instant::now() < deadline,
            "generated partial take did not finish probing"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub fn media_clips(timeline: &Timeline, id: MediaId) -> Vec<&Clip> {
    timeline
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .filter(|clip| clip.source.media_id() == Some(id))
        .collect()
}
