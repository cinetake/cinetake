//! Generated command acceptance: no playback device, GPU, paint or project files.
use crate::{
    EditorApp,
    document::Document,
    palette_commands::{self, Command},
    ui,
};
use ct_model::{
    Clip, ClipId, ClipSource, Group, Project, Time, Timeline,
    captions::{Caption, CaptionFade, CaptionId, CaptionTrack},
};
use egui::Context;

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

fn cue(id: u64, start: i64, end: i64, text: &str) -> Caption {
    let mut track = CaptionTrack::default();
    track.add(ms(start), ms(end), text.into());
    let mut cue = track.cues.remove(0);
    cue.id = CaptionId(id);
    cue.identifier = Some(format!("source-{text}"));
    cue.settings = "align:start".into();
    cue.style.text.bold = true;
    cue.style.text.color = [31, 63, 127, 255];
    cue.fade = Some(CaptionFade::preset(ms(end - start)));
    cue
}

fn command(id: &str) -> Command {
    let mut commands = palette_commands::all()
        .into_iter()
        .filter(|command| command.stable_id() == id);
    let command = commands
        .next()
        .unwrap_or_else(|| panic!("missing command {id}"));
    assert!(commands.next().is_none(), "duplicate command {id}");
    command
}

struct Fixture {
    ctx: Context,
    app: EditorApp,
    before: Project,
    source_json: String,
}

impl Fixture {
    fn new(mut project: Project) -> Self {
        project.timeline.captions.sort();
        project.timeline.validate().unwrap();
        let source_json = project.to_json(None).unwrap();
        let before = Project::from_json(&source_json, None).unwrap();
        assert_eq!(before.to_json(None).unwrap(), source_json);
        let ctx = Context::default();
        let mut app =
            EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
        app.doc = Document::new(before.clone(), None);
        Self {
            ctx,
            app,
            before,
            source_json,
        }
    }

    fn execute(&mut self, id: &str) {
        let command = command(id);
        assert!(command.enabled(&self.app), "command disabled: {id}");
        command.execute(&mut self.app, &self.ctx);
    }

    fn assert_history(&mut self, before: &Project, after: &Project, prior: Option<u64>, next: u64) {
        assert_eq!(self.app.doc.editor.undo_id(), Some(next));
        self.execute("action.action-undo");
        assert_eq!(self.app.root_project(), before);
        assert_eq!(self.app.doc.editor.undo_id(), prior);
        self.execute("action.action-redo");
        assert_eq!(self.app.root_project(), after);
        assert_eq!(self.app.doc.editor.undo_id(), Some(next));
        assert!(!self.app.doc.editor.can_redo());
        after.timeline.validate().unwrap();
        assert_eq!(
            Project::from_json(&after.to_json(None).unwrap(), None).unwrap(),
            *after
        );
        assert_eq!(self.before.to_json(None).unwrap(), self.source_json);
    }
}

#[test]
fn actual_palette_add_after_loaded_max_selects_the_new_exact_cue_with_one_undo() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut project = Project::default();
    project.timeline.captions.cues = vec![
        cue(u64::MAX, 0, 1000, "loaded-high"),
        cue(0, 2000, 3000, "loaded-zero"),
        cue(1, 4000, 5000, "loaded-one"),
    ];
    let mut fixture = Fixture::new(project);
    // Preserve an arbitrary tick, not a rounded frame/millisecond clock.
    let at = ms(6000) + Time(7);
    fixture.app.state.playhead = at;
    ui::captions::select(&mut fixture.app, Some(CaptionId(u64::MAX)));
    let before = fixture.before.clone();
    fixture.execute("context.AddCaption");
    let selected = fixture
        .app
        .state
        .timeline
        .captions
        .selected
        .expect("new cue selected");
    assert!(![0, 1, u64::MAX].contains(&selected.0));
    assert_eq!(fixture.app.state.active_tool, ui::tools::Tool::Captions);
    assert!(fixture.app.settings.show_tools);
    assert_eq!(fixture.app.state.playhead, at);
    let mut expected = before.clone();
    let mut ordinary = CaptionTrack::default();
    ordinary.add(at, at + ms(2000), "Your caption".into());
    let mut added = ordinary.cues.remove(0);
    added.id = selected;
    expected.timeline.captions.cues.push(added.clone());
    expected.timeline.captions.sort();
    assert_eq!(
        fixture.app.project().timeline.captions.cue(selected),
        Some(&added)
    );
    assert_eq!(fixture.app.root_project(), &expected);
    fixture.assert_history(&before, &expected, None, 1);
}

#[test]
fn actual_copy_paste_and_ungroup_keep_loaded_high_caption_owners_and_one_undo_each() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut child = Timeline::with_tracks(1);
    child
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(1000),
                ClipSource::Color([90, 120, 150, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    child
        .captions
        .cues
        .push(cue(u64::MAX - 1, 100, 900, "nested-source"));
    let mut project = Project::default();
    let source = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(1000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(ms(1000)),
            ),
        )
        .unwrap();
    let color = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                ms(1000),
                ms(1000),
                ClipSource::Color([10, 20, 30, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project.timeline.captions.cues = vec![
        cue(u64::MAX, 3000, 4000, "parent-high"),
        cue(0, 5000, 6000, "parent-zero"),
        cue(1, 7000, 8000, "parent-one"),
    ];
    let mut fixture = Fixture::new(project);
    let before = fixture.before.clone();
    fixture.app.state.selection = vec![source];
    fixture.execute("action.action-copy");
    assert_eq!(fixture.app.root_project(), &before);
    assert_eq!(fixture.app.doc.editor.undo_id(), None);
    let clipboard = fixture.app.state.clipboard.clone().unwrap();
    assert_eq!(clipboard.clips.len(), 1);
    assert_eq!(
        clipboard.clips[0].1.source,
        before.timeline.clip(source).unwrap().source
    );
    fixture.app.state.playhead = ms(2000);
    fixture.execute("action.action-paste");
    let [pasted] = fixture.app.state.selection.as_slice() else {
        panic!("paste selects its new Group")
    };
    let pasted: ClipId = *pasted;
    assert!(![source, color].contains(&pasted));
    assert_eq!(
        fixture.app.root_project().timeline.clip(source),
        before.timeline.clip(source)
    );
    assert_eq!(
        fixture.app.root_project().timeline.clip(color),
        before.timeline.clip(color)
    );
    assert_eq!(
        fixture.app.root_project().timeline.captions,
        before.timeline.captions
    );
    let after_paste = fixture.app.root_project().clone();
    let wrapper = after_paste.timeline.clip(pasted).unwrap();
    assert_eq!((wrapper.start, wrapper.duration), (ms(2000), ms(1000)));
    let actual_child = after_paste.timeline.at_path(&[pasted]).unwrap();
    let mut expected_child = before.timeline.at_path(&[source]).unwrap().clone();
    assert_eq!(actual_child.tracks.len(), 1);
    assert_eq!(actual_child.tracks[0].clips.len(), 1);
    assert_eq!(actual_child.captions.cues.len(), 1);
    expected_child.tracks[0].id = actual_child.tracks[0].id;
    expected_child.tracks[0].clips[0].id = actual_child.tracks[0].clips[0].id;
    expected_child.captions.cues[0].id = actual_child.captions.cues[0].id;
    // Parent structure ends at4; normal child remap allocates5/6/7.
    assert_eq!(actual_child.tracks[0].id.0, 5);
    assert_eq!(actual_child.tracks[0].clips[0].id.0, 6);
    assert_eq!(actual_child.captions.cues[0].id.0, 7);
    assert_eq!(pasted.0, 8);
    // Include the private serialized counter in the exact content oracle.
    let mut expected_child = serde_json::to_value(&expected_child).unwrap();
    assert_eq!(expected_child["next_id"], serde_json::json!(2));
    expected_child["next_id"] = serde_json::json!(7);
    assert_eq!(serde_json::to_value(actual_child).unwrap(), expected_child);
    assert_eq!(fixture.app.state.clipboard, Some(clipboard.clone()));
    fixture.assert_history(&before, &after_paste, None, 1);

    // Undo prunes selection; select the restored instance as the user would.
    fixture.app.state.selection = vec![pasted];
    fixture.execute("action.group-ungroup");
    let [flattened] = fixture.app.state.selection.as_slice() else {
        panic!("ungroup selects its child picture")
    };
    let flattened = *flattened;
    assert!(![source, color, pasted].contains(&flattened));
    let after_ungroup = fixture.app.root_project().clone();
    assert!(after_ungroup.timeline.clip(pasted).is_none());
    assert_eq!(
        after_ungroup.timeline.clip(source),
        before.timeline.clip(source)
    );
    assert_eq!(
        after_ungroup.timeline.clip(color),
        before.timeline.clip(color)
    );
    assert_eq!(
        after_ungroup.timeline.clip(flattened).unwrap().source,
        ClipSource::Color([90, 120, 150, 255])
    );
    let cues = &after_ungroup.timeline.captions.cues;
    assert_eq!(cues.len(), 4);
    assert!(![0, 1, u64::MAX].contains(&cues[0].id.0));
    let mut expected_cue = before.timeline.at_path(&[source]).unwrap().captions.cues[0].clone();
    expected_cue.id = cues[0].id;
    expected_cue.start = ms(2100);
    expected_cue.end = ms(2900);
    assert_eq!(cues[0], expected_cue);
    assert_eq!(&cues[1..], &before.timeline.captions.cues);
    assert_eq!(fixture.app.state.clipboard, Some(clipboard));
    fixture.assert_history(&after_paste, &after_ungroup, Some(1), 2);
}
