use super::*;
use std::{fs, path::PathBuf, process::Command};

pub(super) type Ui = Harness<'static, Option<EditorApp>>;
pub(super) const TITLE: &str = "日本語";

pub(super) struct Input {
    directory: FailureArtifacts,
    pub source: PathBuf,
    bytes: Vec<u8>,
    modified: std::time::SystemTime,
}
impl Input {
    pub fn new(seconds: usize, titles: bool) -> Self {
        let directory = FailureArtifacts::new("ct-audio-choice-extras-");
        let mut a = vec![0_i16; 16_000 * seconds];
        let mut b = vec![0_i16; 16_000 * seconds];
        a[8_000..12_000].fill(-2_048);
        a[40_000..44_000].fill(2_048);
        b[16_000..20_000].fill(4_096);
        b[32_000..36_000].fill(-8_192);
        let a_path = directory.path().join("a.wav");
        let b_path = directory.path().join("b.wav");
        joint::write_wav(&a_path, &a);
        joint::write_wav(&b_path, &b);
        let mut source = joint::mux(directory.path(), &a_path, &b_path, &seconds.to_string());
        if titles {
            let titled = directory.path().join("joint-titled.mkv");
            let mut command = Command::new(ffmpeg_tools::tool("ffmpeg"));
            command
                .args([
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-nostdin",
                    "-n",
                    "-copyts",
                    "-i",
                ])
                .arg(&source)
                .args(["-map", "0", "-c", "copy", "-metadata:s:a:0"])
                .arg(format!("title={TITLE}"))
                .arg("-metadata:s:a:1")
                .arg(format!("title={TITLE}"))
                .args(["-avoid_negative_ts", "disabled"])
                .arg(&titled);
            fs::write(
                directory.path().join("titles.command.txt"),
                format!("{command:?}\n"),
            )
            .unwrap();
            let output = command.output().unwrap();
            fs::write(directory.path().join("titles.stdout.log"), &output.stdout).unwrap();
            fs::write(directory.path().join("titles.stderr.log"), &output.stderr).unwrap();
            assert!(
                output.status.success(),
                "generated title remux prerequisite"
            );
            source = titled;
        }
        let info = ct_media::probe(&source).unwrap();
        assert_eq!(info.video.iter().map(|s| s.index).collect::<Vec<_>>(), [0]);
        assert_eq!(
            info.audio.iter().map(|s| s.index).collect::<Vec<_>>(),
            [1, 2]
        );
        if titles {
            assert!(
                info.audio.iter().all(|s| s.title.as_deref() == Some(TITLE)),
                "actual duplicate source titles prerequisite"
            );
        }
        let bytes = fs::read(&source).unwrap();
        let modified = fs::metadata(&source).unwrap().modified().unwrap();
        Self {
            directory,
            source,
            bytes,
            modified,
        }
    }

    pub fn fresh(&self, language: Language) -> (Ui, ClipId) {
        let mut h = harness_with_playback(language, ThemeChoice::Dark, false);
        h.set_size(egui::vec2(1440.0, 1200.0));
        h.run_idle();
        app(&mut h).settings.show_properties = false;
        app(&mut h).settings.show_tools = false;
        app(&mut h).import_files(vec![self.source.clone()]);
        run_until(&mut h, |a| !a.root_project().media.is_empty());
        h.run_idle();
        let item = app(&mut h).root_project().media[0].clone();
        assert_eq!(item.path, self.source);
        assert_eq!(
            app(&mut h).media.get(item.id).unwrap().status,
            ct_app::media_library::EntryStatus::Ready
        );
        let id = app(&mut h)
            .add_media_to_timeline(item.id, 0, Time::from_millis(1000))
            .unwrap();
        assert_eq!(
            app(&mut h).project().timeline.clip(id).unwrap().source,
            ClipSource::Media {
                media: item.id,
                video_stream: Some(0),
                audio_stream: Some(1)
            }
        );
        app(&mut h)
            .edit("Generated stream chooser context", |p| {
                p.settings.canvas = [640, 360];
                let at = p.timeline.find(id).unwrap();
                p.timeline.tracks[at.track].clips[at.index].name =
                    Some("Generated stream choice".into());
                let cue = p.timeline.captions.add(
                    Time::from_millis(500),
                    Time::from_millis(1500),
                    "Manual caption stays independent".into(),
                );
                p.timeline.captions.cue_mut(cue).unwrap().identifier =
                    Some("existing-manual-cue".into());
                Ok(())
            })
            .unwrap();
        app(&mut h).set_selection(vec![id]);
        app(&mut h).state.playhead = Time::from_millis(1700);
        app(&mut h).state.timeline.range = Some((Time::from_millis(1200), Time::from_millis(2300)));
        let model = self.directory.path().join("mock-existing-model.bin");
        let vad = self.directory.path().join("mock-existing-vad.bin");
        fs::write(
            &model,
            b"explicit fixture path only; never sent to inference",
        )
        .unwrap();
        fs::write(&vad, b"explicit fixture path only; never sent to inference").unwrap();
        assert!(review::configure(app(&mut h), model, vad));
        h.run_idle();
        self.check();
        (h, id)
    }

    pub fn check(&self) {
        assert_eq!(fs::read(&self.source).unwrap(), self.bytes);
        assert_eq!(
            fs::metadata(&self.source).unwrap().modified().unwrap(),
            self.modified
        );
    }
}

pub(super) fn label() -> String {
    ct_i18n::tr("prop-audio-stream")
}
pub(super) fn option(index: usize) -> String {
    ct_i18n::tr!(
        "prop-audio-stream-option",
        index = index.to_string(),
        channels = "1",
        rate = "16000"
    )
}

pub(super) fn option_label(h: &Ui, index: usize) -> String {
    let metadata = option(index);
    let labels: Vec<_> = h
        .query_all_by_role(Role::Button)
        .filter_map(|node| node.accesskit_node().label())
        .filter(|text| text.contains(&metadata))
        .collect();
    assert_eq!(
        labels.len(),
        1,
        "each global audio index needs one distinct real option: {labels:?}"
    );
    labels[0].clone()
}

pub(super) fn open(h: &mut Ui) {
    h.get_by_role_and_label(Role::ComboBox, &label())
        .scroll_to_me();
    h.run_idle();
    let combo_label = label();
    let combo = h.get_by_role_and_label(Role::ComboBox, &combo_label);
    assert!(!combo.accesskit_node().is_disabled());
    combo.click();
    h.run_steps(3);
}

pub(super) fn choose(h: &mut Ui, index: usize) {
    open(h);
    let text = option_label(h, index);
    h.get_by_role_and_label(Role::Button, &text).click();
    h.run_idle();
}

pub(super) fn expected(project: &Project, id: ClipId, index: usize) -> Project {
    let mut result = project.clone();
    let at = result.timeline.find(id).unwrap();
    let ClipSource::Media { audio_stream, .. } =
        &mut result.timeline.tracks[at.track].clips[at.index].source
    else {
        panic!("Media source");
    };
    *audio_stream = Some(index);
    result
}

#[derive(Debug, PartialEq)]
pub(super) struct Snapshot {
    pub project: Project,
    json: String,
    pub undo: Option<u64>,
    redo: Option<u64>,
    revision: u64,
    epoch: u64,
    document: u64,
    path: Vec<ClipId>,
    selection: Vec<ClipId>,
    playhead: Time,
    range: Option<(Time, Time)>,
}
impl Snapshot {
    pub fn take(h: &mut Ui) -> Self {
        let a = app(h);
        Self {
            project: a.root_project().clone(),
            json: a.root_project().to_json(None).unwrap(),
            undo: a.doc.editor.undo_id(),
            redo: a.doc.editor.redo_id(),
            revision: a.doc.editor.revision(),
            epoch: a.doc.editor.identity_epoch(),
            document: a.doc.instance_id(),
            path: a.doc.editor.path().to_vec(),
            selection: a.state.selection.clone(),
            playhead: a.state.playhead,
            range: a.state.timeline.range,
        }
    }
    pub fn check(&self, h: &mut Ui) {
        assert_eq!(&Self::take(h), self);
    }
    pub fn changed(&self, h: &mut Ui, wanted: &Project) {
        assert_eq!(app(h).root_project(), wanted);
        assert_eq!(
            app(h).root_project().to_json(None).unwrap(),
            wanted.to_json(None).unwrap()
        );
        assert_eq!(app(h).state.selection, self.selection);
        assert_eq!(app(h).state.playhead, self.playhead);
        assert_eq!(app(h).state.timeline.range, self.range);
        assert!(!app(h).player.is_playing());
        let changed = app(h).doc.editor.undo_id();
        assert_ne!(changed, self.undo);
        app(h).state.run(Action::Undo);
        h.run_idle();
        assert_eq!(app(h).root_project(), &self.project);
        assert_eq!(app(h).root_project().to_json(None).unwrap(), self.json);
        assert_eq!(app(h).doc.editor.undo_id(), self.undo);
        app(h).state.run(Action::Redo);
        h.run_idle();
        assert_eq!(app(h).root_project(), wanted);
        assert_eq!(app(h).doc.editor.undo_id(), changed);
    }
}

pub(super) fn generate(h: &mut Ui) {
    app(h).settings.show_properties = false;
    app(h).settings.show_tools = true;
    app(h).state.active_tool = ct_app::ui::tools::Tool::Captions;
    h.run_idle();
    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("cap-generate"))
        .click();
    h.run_idle();
    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("cap-generate-start"));
}
