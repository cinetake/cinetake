//! Actual Group-wrapper normalization is included by the unchanged mix UI.
use super::*;
use crate::{document::Document, silence_review::commands::Command};
use ct_model::audio::Normalize;
use egui::accesskit::Role;
use egui_kittest::{Harness, kittest::Queryable};

struct TinyFixture {
    directory: tempfile::TempDir,
    path: PathBuf,
    bytes: Vec<u8>,
}
impl TinyFixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("group-child-with-digital-zero.wav");
        let data = 4 * 48_000_u32 * 4;
        let mut bytes = b"RIFF".to_vec();
        bytes.extend_from_slice(&(36 + data).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        for value in [16_u32, 0x0001_0003, 48_000, 192_000, 0x0020_0004] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data.to_le_bytes());
        for frame in 0..192_000 {
            let sample: f32 = if (48_000..144_000).contains(&frame) {
                0.0
            } else if frame % 48 < 24 {
                0.001
            } else {
                -0.001
            };
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        std::fs::write(&path, &bytes).unwrap();
        Self {
            directory,
            path,
            bytes,
        }
    }

    fn app(&self, ctx: &Context, normalized: bool) -> EditorApp {
        let mut project = Project::default();
        let info = ct_media::probe(&self.path).unwrap();
        assert_eq!(info.duration, ms(4000));
        let stream = info.audio[0].index;
        project.media.push(MediaItem {
            id: MediaId(1),
            path: self.path.clone(),
            name: "Quiet child of normalized group".into(),
            info,
            cursor: None,
            provenance: None,
        });
        for track in &mut project.timeline.tracks {
            track.magnetic = false;
        }
        let clip = Clip::new(
            Time::ZERO,
            ms(4000),
            ClipSource::Media {
                media: MediaId(1),
                video_stream: None,
                audio_stream: Some(stream),
            },
            Time::ZERO,
            Some(ms(4000)),
        );
        project.timeline.insert_clip(0, clip).unwrap();
        project
            .timeline
            .insert_clip(
                1,
                Clip::new(
                    Time::ZERO,
                    ms(4000),
                    ClipSource::Color([40, 80, 120, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        let caption = project.timeline.captions.add(
            ms(500),
            ms(3800),
            "Both authored caption curves remain ordinary edit data".into(),
        );
        let caption = project.timeline.captions.cue_mut(caption).unwrap();
        caption.fade = Some(CaptionFade::preset(ms(3300)));
        caption.typewriter = Some(CaptionTypewriter::preset(ms(3300)));
        caption.identifier = Some("retained-caption-id".into());
        caption.settings = "align:start".into();
        // The child has no leveling/normalization. Only the authored wrapper does.
        // Moving the entire child timeline also retains its manual caption curves.
        let child = std::mem::take(&mut project.timeline);
        project.timeline.add_track(0);
        project.timeline.tracks[0].magnetic = false;
        let mut wrapper = Clip::new(
            Time::ZERO,
            ms(4000),
            ClipSource::Group(Box::new(Group::new(child))),
            Time::ZERO,
            Some(ms(4000)),
        );
        wrapper.audio.effects.normalize = normalized.then_some(Normalize { peak_db: -1.0 });
        let selected = project.timeline.insert_clip(0, wrapper).unwrap();
        let mut app =
            EditorApp::new_without_playback(ctx, crate::app::tests::settings(), None, None);
        app.doc = Document::new(project, None);
        app.media.reset_for(app.doc.root_project());
        app.set_selection(vec![selected]);
        app.silence_review.composition.settings = Settings {
            threshold_db: -40.0,
            minimum_ms: 200,
            padding_ms: 100,
        };
        app
    }
}

#[test]
fn actual_normalized_group_mix_review_preserves_children_and_one_undo() {
    if crate::isolated_ui_test::run() {
        return;
    }
    // Frozen literal: absent wrapper normalization, |0.001| < 0.01. With the
    // existing +24 dB cap, its peak is about 0.01585 (>0.01, also after -3 dB mono
    // mapping). Only digital zero [1,3)s is quiet; 100 ms inward padding is exact.
    let fixture = TinyFixture::new();
    let ctx = Context::default();
    let mut original = fixture.app(&ctx, false);
    let original_history = history(&original);
    assert!(start(&mut original, &ctx));
    let deadline = Instant::now() + Duration::from_secs(20);
    while original.silence_review.composition.phase == Phase::Pending {
        super::super::super::runtime::update(&mut original, &ctx);
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    assert_eq!(original.silence_review.composition.phase, Phase::Ready);
    assert_eq!(ranges(&original), [ms(100)..ms(3900)]);
    assert_eq!(history(&original), original_history);
    drop(original);

    let mut h = Harness::builder()
        .with_size(egui::vec2(1000.0, 1400.0))
        .build_ui_state(
            |ui, app: &mut Option<EditorApp>| {
                let app = app.get_or_insert_with(|| fixture.app(ui.ctx(), true));
                super::super::super::runtime::update(app, ui.ctx());
                super::super::panel::show(ui, app);
            },
            None,
        );
    h.run_steps(3);
    let before = history(h.state().as_ref().unwrap());
    let wrapper_audio = before.0.timeline.tracks[0].clips[0].audio.clone();
    let ClipSource::Group(original_group) = &before.0.timeline.tracks[0].clips[0].source else {
        panic!("fixture must retain the authored group wrapper");
    };
    let children = original_group.timeline.clone();
    assert!(children.tracks[0].clips[0].audio.effects.is_empty());
    assert!(can_start(h.state().as_ref().unwrap()));
    h.get_by_label(&ct_i18n::tr("composition-silence-title"))
        .click();
    h.run_steps(20);
    let _ = h.get_by_label(&ct_i18n::tr("composition-silence-limits"));
    let analyze = Command::CompositionAnalyze.label();
    h.get_by_role_and_label(Role::Button, &analyze)
        .scroll_to_me();
    h.run_steps(20);
    h.get_by_role_and_label(Role::Button, &analyze).click();
    h.run_steps(3);
    let deadline = Instant::now() + Duration::from_secs(20);
    while h.state().as_ref().unwrap().silence_review.composition.phase == Phase::Pending {
        h.run_steps(1);
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    let app = h.state().as_ref().unwrap();
    assert_eq!(
        app.silence_review.composition.phase,
        Phase::Ready,
        "{:?}",
        app.silence_review.composition.error
    );
    assert_eq!(ranges(app), [ms(1100)..ms(2900)]);
    assert_eq!(
        app.silence_review
            .composition
            .report
            .as_ref()
            .unwrap()
            .rendered_frames,
        192_000
    );
    assert_eq!(history(app), before);
    let select = ct_i18n::tr!(
        "composition-silence-select",
        start = ms(1100).clock(),
        end = ms(2900).clock()
    );
    h.get_by_role_and_label(Role::Button, &select)
        .scroll_to_me();
    h.run_steps(20);
    h.get_by_role_and_label(Role::Button, &select).click();
    h.run_steps(3);
    assert_eq!(
        current_cut(h.state().as_ref().unwrap()),
        Ok(ms(1100)..ms(2900))
    );
    assert_eq!(history(h.state().as_ref().unwrap()), before);
    let mut expected = before.0.clone();
    expected
        .timeline
        .delete_range(ms(1100), ms(2900), None, true)
        .unwrap();
    let apply = Command::CompositionApply.label();
    h.get_by_role_and_label(Role::Button, &apply).scroll_to_me();
    h.run_steps(20);
    h.get_by_role_and_label(Role::Button, &apply).click();
    h.run_steps(3);
    let app = h.state_mut().as_mut().unwrap();
    assert_eq!(app.root_project(), &expected);
    assert_eq!(app.root_project().media, before.0.media);
    assert_eq!(app.project().timeline.tracks[0].clips.len(), 2);
    for wrapper in &app.project().timeline.tracks[0].clips {
        assert_eq!(wrapper.audio, wrapper_audio);
        let ClipSource::Group(group) = &wrapper.source else {
            panic!("ordinary range deletion must retain editable groups");
        };
        assert_eq!(
            group.timeline, children,
            "child audio and manual caption curves"
        );
    }
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before.0);
    assert!(!app.doc.editor.can_undo());
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &expected);
    let path = fixture
        .directory
        .path()
        .join("group-normalized-mix-reviewed.ctproj");
    app.doc.save_as(&path).unwrap();
    let reopened = Document::open(&path).unwrap();
    assert_eq!(reopened.root_project(), &expected);
    assert_eq!(std::fs::read(&fixture.path).unwrap(), fixture.bytes);
}
