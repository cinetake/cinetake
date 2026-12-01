//! A root watermark remains editable through its visible controls in a locked group.
use ct_app::{EditorApp, scoped_editor::ScopedEditor, settings::Settings, theme::Palette, ui};
use ct_model::{Clip, ClipSource, Group, Project, Time, Timeline, project::Watermark};
use egui::{Modifiers, PointerButton, Pos2, accesskit::Role};
use egui_kittest::{Harness, kittest::Queryable};

static LANGUAGE: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[derive(Clone, Copy, Debug)]
enum Field {
    Size,
    Opacity,
    Margin,
}
impl Field {
    fn value(self, project: &Project) -> f32 {
        let watermark = project.settings.watermark.as_ref().unwrap();
        match self {
            Self::Size => watermark.size,
            Self::Opacity => watermark.opacity,
            Self::Margin => watermark.margin,
        }
    }
}

fn fixture(ctx: &egui::Context) -> EditorApp {
    let mut project = Project::default();
    project.settings.watermark = Some(Watermark::default());
    let duration = Time::from_seconds(4.0);
    let mut child = Timeline::with_tracks(1);
    child
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                duration,
                ClipSource::Color([30, 80, 160, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let group = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                duration,
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(duration),
            ),
        )
        .unwrap();
    project.timeline.tracks[0].locked = true;
    project.timeline.validate().unwrap();
    let mut app = EditorApp::new(
        ctx,
        Settings {
            language: Some(ct_i18n::Language::English),
            ..Default::default()
        },
        None,
        None,
    );
    app.doc.editor = ScopedEditor::new(project);
    assert!(app.doc.editor.focus(vec![group]));
    assert!(app.is_focused_scope_locked());
    assert!(app.state.selection.is_empty());
    app
}

fn pointer(h: &mut Harness<'static, Option<EditorApp>>, position: Pos2, pressed: bool) {
    h.event(egui::Event::PointerMoved(position));
    h.event(egui::Event::PointerButton {
        pos: position,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    });
    h.step();
}

fn check(field: Field) {
    let _language = LANGUAGE.lock().unwrap_or_else(|error| error.into_inner());
    let mut h = Harness::builder()
        .with_size(egui::vec2(900.0, 900.0))
        .build_ui_state(
            |ui, state: &mut Option<EditorApp>| {
                let app = state.get_or_insert_with(|| fixture(ui.ctx()));
                let palette = Palette::of(ui);
                ui::project_props::show(ui, app, &palette);
                // This isolated properties harness mirrors EditorApp's release boundary.
                if !ui.input(|input| input.pointer.any_down()) && !ui.ctx().text_edit_focused() {
                    app.finish_live_edit();
                }
            },
            None,
        );
    h.run();
    let before = h.state().as_ref().unwrap().root_project().clone();
    let path = h.state().as_ref().unwrap().doc.editor.path().to_vec();
    let start = match field {
        Field::Size => h
            .get_all_by_role(Role::Slider)
            .next()
            .expect("size slider")
            .rect()
            .center(),
        Field::Opacity => h
            .get_all_by_role(Role::Slider)
            .nth(1)
            .expect("opacity slider")
            .rect()
            .center(),
        Field::Margin => h
            .get_all_by_role(Role::SpinButton)
            .last()
            .expect("margin drag value")
            .rect()
            .center(),
    };
    pointer(&mut h, start, true);
    h.event(egui::Event::PointerMoved(start + egui::vec2(12.0, 0.0)));
    h.step();
    let first = field.value(h.state().as_ref().unwrap().root_project());
    assert!(
        !h.state().as_ref().unwrap().doc.editor.can_undo(),
        "held gesture has not committed history"
    );
    h.event(egui::Event::PointerMoved(start + egui::vec2(28.0, 0.0)));
    h.step();
    let second = field.value(h.state().as_ref().unwrap().root_project());
    assert!(
        !h.state().as_ref().unwrap().doc.editor.can_undo(),
        "multiple live values stay in one gesture"
    );
    pointer(&mut h, start + egui::vec2(28.0, 0.0), false);
    h.run();
    let app = h.state_mut().as_mut().unwrap();
    assert_ne!(
        first,
        field.value(&before),
        "{field:?}: first real pointer update must reach the root watermark"
    );
    assert_ne!(
        second, first,
        "{field:?}: second pointer update must also reach the root watermark"
    );
    assert_eq!(field.value(app.root_project()), second);
    assert_eq!(
        app.root_project().timeline,
        before.timeline,
        "root metadata cannot mutate the locked nested timeline"
    );
    assert_eq!(app.doc.editor.path(), path);
    assert!(app.state.selection.is_empty());
    let after = app.root_project().clone();
    assert!(app.doc.editor.undo(), "release commits one step");
    assert_eq!(app.root_project(), &before);
    assert!(!app.doc.editor.can_undo());
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &after);
}

#[test]
fn watermark_size_drag_in_locked_group_edits_root_once() {
    check(Field::Size);
}
#[test]
fn watermark_opacity_drag_in_locked_group_edits_root_once() {
    check(Field::Opacity);
}
#[test]
fn watermark_margin_drag_in_locked_group_edits_root_once() {
    check(Field::Margin);
}
