use super::super::*;
use ct_capture::{RecordingClock, audio::AudioBlock};
use ct_model::{ClipId, Project};
use std::time::{Duration, Instant};

const RATE: u32 = 48_000;

pub fn held_pointer(h: &mut crate::app::tests::TestHarness, pressed: bool) {
    h.event(egui::Event::PointerButton {
        pos: egui::pos2(-10.0, -10.0),
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    });
    h.step();
    assert_eq!(h.ctx.input(|input| input.pointer.any_down()), pressed);
}

pub struct Source {
    directory: tempfile::TempDir,
    pub path: PathBuf,
    pub clock: RecordingClock,
    opened_elapsed: Time,
    sender: crossbeam_channel::Sender<AudioBlock>,
    expected: Vec<f32>,
}

impl Source {
    pub fn new() -> (Self, VoiceRecorder) {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("Source adoption Ä.mka");
        let clock = RecordingClock::start();
        clock.pause();
        let opened_elapsed = clock.now();
        let (sender, receiver) = crossbeam_channel::bounded(2);
        let recorder =
            VoiceRecorder::from_blocks(receiver, RATE, clock.clone(), path.clone()).unwrap();
        (
            Self {
                directory,
                path,
                clock,
                opened_elapsed,
                sender,
                expected: Vec::new(),
            },
            recorder,
        )
    }

    pub fn send_pcm(&mut self) {
        assert!(!self.clock.is_paused());
        let start = Instant::now();
        let span = Duration::from_millis(10);
        // Keep the entire generated callback after begin and before a caller's
        // immediate pause. Its timestamps are exact; this wait only lets the
        // public recording clock reach the synthetic packet's end.
        std::thread::sleep(span);
        let received = start + span;
        let prefix = self.clock.at(start).unwrap().to_samples(RATE);
        self.expected.resize(prefix as usize * 2, 0.0);
        let samples: Vec<_> = (0..480).flat_map(|_| [0.25, -0.125]).collect();
        self.expected.extend_from_slice(&samples);
        self.sender.send(AudioBlock { received, samples }).unwrap();
    }

    pub fn verify_returned(&mut self, recorder: Box<VoiceRecorder>) {
        assert_eq!(recorder.output(), self.path);
        assert_eq!(recorder.elapsed(), self.opened_elapsed);
        assert!(
            self.clock.is_paused(),
            "rejection cannot start the source clock"
        );
        assert!(!recorder.has_failed());
        recorder.begin();
        self.send_pcm();
        let recording = (*recorder).stop().unwrap();
        assert_eq!(recording.path, self.path);
        self.assert_pcm();
    }

    pub fn assert_pcm(&self) {
        let mut decoder = ct_media::AudioDecoder::open(&self.path, None, RATE, 2).unwrap();
        let mut actual = Vec::new();
        while let Some(block) = decoder.next_chunk().unwrap() {
            actual.extend(block.samples);
            assert!(
                actual.len() <= self.expected.len(),
                "unexpected extra samples"
            );
        }
        assert_eq!(
            actual, self.expected,
            "source ownership preserves accepted PCM"
        );
    }

    pub fn clean(self) {
        drop(self.sender);
        self.directory
            .close()
            .expect("close generated source-adoption fixture");
    }
}

pub fn begin_at_end(app: &mut EditorApp, recorder: VoiceRecorder) -> Time {
    // An empty or ended timeline cannot start playback or output timeline audio.
    let start = app.timeline_end();
    app.state.playhead = start;
    assert!(begin_from_recorder(app, recorder).is_ok());
    assert!(!app.player.is_playing());
    start
}

pub fn rejected(app: &mut EditorApp, recorder: VoiceRecorder) -> Box<VoiceRecorder> {
    match begin_from_recorder(app, recorder) {
        Err(recorder) => recorder,
        Ok(()) => {
            // Stop the mistakenly accepted source before the baseline assertion
            // unwinds; all output belongs to this test's private TempDir.
            finish(app);
            panic!("source adoption must reject an ineligible editor and return its recorder");
        }
    }
}

pub struct Snapshot {
    pub project: Project,
    pub undo: Option<u64>,
    revision: u64,
    document: u64,
    scope: Vec<ClipId>,
    playhead: Time,
    position: Time,
    playing: bool,
    muted: bool,
}

impl Snapshot {
    pub fn of(app: &EditorApp) -> Self {
        Self {
            project: app.root_project().clone(),
            undo: app.doc.editor.undo_id(),
            revision: app.doc.editor.revision(),
            document: app.doc.instance_id(),
            scope: app.doc.editor.path().to_vec(),
            playhead: app.state.playhead,
            position: app.player.position(),
            playing: app.player.is_playing(),
            muted: app.player.is_muted(),
        }
    }

    pub fn assert_unchanged(&self, app: &EditorApp) {
        assert_eq!(app.root_project(), &self.project);
        assert_eq!(app.doc.editor.undo_id(), self.undo);
        assert_eq!(app.doc.editor.revision(), self.revision);
        assert_eq!(app.doc.instance_id(), self.document);
        assert_eq!(app.doc.editor.path(), self.scope);
        assert_eq!(app.state.playhead, self.playhead);
        assert_eq!(app.player.position(), self.position);
        assert_eq!(app.player.is_playing(), self.playing);
        assert_eq!(app.player.is_muted(), self.muted);
    }
}
