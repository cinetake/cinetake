//! Caption entrance motion in the properties panel and the palette on generated
//! data: one Undo step per change, locked scopes, save and reopen.

use super::*;
use crate::document::Document;
use crate::{palette_commands, ui::captions};
use ct_model::captions::{CaptionFade, CaptionSlideIn, CaptionTypewriter};
use ct_model::{Clip, ClipSource, Group, Project, Timeline};
use egui::accesskit::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

/// One cue (1 s to 3 s) with the other animation channels set, so that every
/// motion edit can be checked to leave them alone.
fn project() -> (Project, CaptionId) {
    let mut project = Project::default();
    project.settings.canvas = [640, 360];
    let id = project
        .timeline
        .captions
        .add(ms(1000), ms(3000), "Moving words".into());
    let cue = project.timeline.captions.cue_mut(id).unwrap();
    cue.fade = Some(CaptionFade::preset(ms(2000)));
    cue.typewriter = Some(CaptionTypewriter::preset(ms(2000)));
    cue.slide_in = Some(CaptionSlideIn::preset(ms(2000)));
    (project, id)
}

fn app_with(ctx: &egui::Context, project: Project, id: CaptionId) -> EditorApp {
    let mut app = EditorApp::new_without_playback(ctx, crate::app::tests::settings(), None, None);
    app.doc = Document::new(project, None);
    captions::select(&mut app, Some(id));
    app
}

fn command(id: &str) -> palette_commands::Command {
    let mut found = palette_commands::all()
        .into_iter()
        .filter(|command| command.stable_id() == id);
    let command = found
        .next()
        .unwrap_or_else(|| panic!("missing command {id}"));
    assert!(found.next().is_none(), "duplicate {id}");
    command
}

fn motion(app: &EditorApp, id: CaptionId) -> Option<CaptionMotion> {
    app.project()
        .timeline
        .captions
        .cue(id)
        .unwrap()
        .motion
        .clone()
}

type PanelHarness = Harness<'static, Option<EditorApp>>;

fn panel(project: Project, id: CaptionId) -> PanelHarness {
    let mut h = Harness::builder()
        .with_size(egui::vec2(520.0, 1000.0))
        .build_ui_state(
            move |ui, state: &mut Option<EditorApp>| {
                let app = state.get_or_insert_with(|| app_with(ui.ctx(), project.clone(), id));
                let palette = crate::theme::Palette::of(ui);
                captions::show(ui, app, &palette);
            },
            None,
        );
    h.run_steps(3);
    h
}

fn app(h: &mut PanelHarness) -> &mut EditorApp {
    h.state_mut().as_mut().unwrap()
}

fn choose(h: &mut PanelHarness, style: &str) {
    let combo = tr("cap-motion");
    h.get_by_role_and_label(Role::ComboBox, &combo)
        .scroll_to_me();
    h.run_steps(2);
    h.get_by_role_and_label(Role::ComboBox, &combo).click();
    h.run_steps(2);
    h.get_by_label(style).click();
    h.run_steps(3);
}

#[test]
fn choosing_an_entrance_and_its_exit_are_one_undo_step_each_and_are_saved() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (before, id) = project();
    let mut h = panel(before.clone(), id);
    choose(&mut h, &tr("cap-motion-bounce"));
    let mut expected = before.clone();
    expected.timeline.captions.cue_mut(id).unwrap().motion =
        Some(CaptionMotion::preset(CaptionMotionStyle::Bounce, ms(2000)));
    let a = app(&mut h);
    assert_eq!(
        a.root_project(),
        &expected,
        "only the motion channel changes"
    );
    assert_eq!(
        a.doc.editor.undo_label(),
        Some(
            Command::SetMotion(CaptionMotionStyle::Bounce)
                .label()
                .as_str()
        )
    );
    assert!(a.doc.editor.undo());
    assert_eq!(a.root_project(), &before);
    assert!(!a.doc.editor.can_undo(), "one step");
    assert!(a.doc.editor.redo());
    assert_eq!(a.root_project(), &expected);
    h.run_steps(3);

    // The exit checkbox: one more step that keeps the entrance duration.
    let exit = tr("cap-motion-exit");
    h.get_by_role_and_label(Role::CheckBox, &exit)
        .scroll_to_me();
    h.run_steps(2);
    h.get_by_role_and_label(Role::CheckBox, &exit).click();
    h.run_steps(3);
    let mut with_exit = expected.clone();
    with_exit.timeline.captions.cue_mut(id).unwrap().motion = Some(CaptionMotion::new(
        CaptionMotionStyle::Bounce,
        ms(2000),
        CaptionMotionStyle::Bounce.default_duration(),
        true,
    ));
    let a = app(&mut h);
    assert_eq!(a.root_project(), &with_exit);
    let step = a.doc.editor.undo_id();
    assert!(a.doc.editor.undo());
    assert_eq!(a.root_project(), &expected);
    assert!(a.doc.editor.redo());
    assert_eq!(a.doc.editor.undo_id(), step);
    h.run_steps(3);

    // Switching the style keeps the curve; None removes only the motion.
    choose(&mut h, &tr("cap-motion-pop"));
    let a = app(&mut h);
    let pop = motion(a, id).unwrap();
    assert_eq!(pop.style, CaptionMotionStyle::Pop);
    assert_eq!(
        pop.progress,
        with_exit
            .timeline
            .captions
            .cue(id)
            .unwrap()
            .motion
            .as_ref()
            .unwrap()
            .progress
    );
    let saved = a.root_project().clone();
    assert_eq!(saved.required_version(), 47);

    // Save and reopen keeps the motion and writes format 47.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("motion.ctproj");
    assert!(a.save_to(&path));
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"version\": 47,"), "{text}");
    let reopened = Document::open(&path).unwrap();
    assert_eq!(reopened.root_project().timeline, saved.timeline);

    h.run_steps(3);
    choose(&mut h, &tr("cap-animation-none"));
    let a = app(&mut h);
    let mut cleared = saved.clone();
    cleared.timeline.captions.cue_mut(id).unwrap().motion = None;
    assert_eq!(a.root_project(), &cleared);
    assert!(a.root_project().required_version() < 47);
    assert!(a.doc.editor.undo());
    assert_eq!(a.root_project(), &saved);
}

#[test]
fn a_duration_drag_is_one_undo_step_and_is_bounded() {
    let ctx = egui::Context::default();
    let (mut project, id) = project();
    project.timeline.captions.cue_mut(id).unwrap().motion = Some(CaptionMotion::new(
        CaptionMotionStyle::Rise,
        ms(2000),
        ms(400),
        true,
    ));
    let before = project.clone();
    let mut app = app_with(&ctx, project, id);
    // Steps of one drag: each sets an absolute value, they never add up.
    for value in [500, 700, 5000, 650] {
        set_duration(&mut app, id, ms(value));
    }
    app.finish_live_edit();
    let expected = CaptionMotion::new(CaptionMotionStyle::Rise, ms(2000), ms(650), true);
    assert_eq!(motion(&app, id), Some(expected.clone()));
    assert_eq!(expected.duration(), ms(650));
    assert!(expected.has_exit(ms(2000)));
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before);
    assert!(!app.doc.editor.can_undo(), "the whole drag is one step");
    assert!(app.doc.editor.redo());

    // The bounds hold: below 0.1 s and above 2 s are clamped; the cue fits both edges.
    set_duration(&mut app, id, ms(10));
    app.finish_live_edit();
    assert_eq!(
        motion(&app, id).unwrap().duration(),
        CaptionMotion::MIN_DURATION
    );
    set_duration(&mut app, id, ms(9000));
    app.finish_live_edit();
    let long = motion(&app, id).unwrap();
    assert_eq!(
        long.progress.durations(ms(2000)),
        Some((ms(1000), ms(1000)))
    );

    // Other channels stay as they were.
    let cue = app.project().timeline.captions.cue(id).unwrap();
    let original = before.timeline.captions.cue(id).unwrap();
    assert_eq!(cue.fade, original.fade);
    assert_eq!(cue.typewriter, original.typewriter);
    assert_eq!(cue.slide_in, original.slide_in);
    assert_eq!(
        (cue.start, cue.end, &cue.text),
        (original.start, original.end, &original.text)
    );
}

/// Entering and leaving the duration field without typing (Enter after a click, or
/// Tab during keyboard traversal) writes the shown value back. That must neither
/// round an odd entrance nor restart a curve that keeps a trim's or retime's phase.
#[test]
fn leaving_the_duration_field_unchanged_keeps_the_motion() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let label = tr("cap-motion-duration");

    // A canonical Pop on a 7-frame cue at 30 fps: 0.2333... s.
    let mut project = Project::default();
    project.settings.canvas = [640, 360];
    let length = Time(164_640_000);
    let short = project
        .timeline
        .captions
        .add(ms(1000), ms(1000) + length, "Short".into());
    project.timeline.captions.cue_mut(short).unwrap().motion =
        Some(CaptionMotion::preset(CaptionMotionStyle::Pop, length));
    let before = project.clone();
    let mut h = panel(project, short);
    h.get_by_role_and_label(Role::SpinButton, &label)
        .scroll_to_me();
    h.run_steps(2);
    h.get_by_role_and_label(Role::SpinButton, &label).click();
    h.run_steps(3);
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    let a = app(&mut h);
    a.finish_live_edit();
    assert_eq!(a.root_project(), &before, "click and Enter change nothing");
    assert!(!a.doc.editor.can_undo());

    // A Grow cue trimmed to half progress and sped up 1.5x keeps its phase.
    let mut project = Project::default();
    project.settings.canvas = [640, 360];
    let id = project
        .timeline
        .captions
        .add(ms(1000), ms(3000), "Words".into());
    let cue = project.timeline.captions.cue_mut(id).unwrap();
    let mut kept = CaptionMotion::preset(CaptionMotionStyle::Grow, ms(2000));
    kept.progress.shift(ms(-200));
    kept.progress.map_times(|t| Time(t.ticks() * 2 / 3));
    cue.motion = Some(kept);
    cue.end = cue.start + Time(ms(1800).ticks() * 2 / 3);
    project.timeline.validate().unwrap();
    let before = project.clone();
    let mut h = panel(project, id);
    h.get_by_role_and_label(Role::SpinButton, &label)
        .scroll_to_me();
    h.run_steps(2);
    h.get_by_role_and_label(Role::SpinButton, &label).focus();
    h.run_steps(3);
    h.key_press(egui::Key::Tab);
    h.run_steps(4);
    let a = app(&mut h);
    a.finish_live_edit();
    assert_eq!(a.root_project(), &before, "Tab through changes nothing");
    assert!(!a.doc.editor.can_undo());
}

fn length(app: &EditorApp, id: CaptionId) -> Time {
    let cue = app.project().timeline.captions.cue(id).unwrap();
    cue.end - cue.start
}

#[test]
fn the_exit_toggle_keeps_the_entrance_of_a_trimmed_or_split_cue() {
    let ctx = egui::Context::default();
    // A Pop cue whose start was trimmed 0.5 s to the right, as the caption lane
    // does it: every visual curve keeps its phase, so the entrance is already over.
    let (mut project, trimmed) = project();
    let cue = project.timeline.captions.cue_mut(trimmed).unwrap();
    cue.motion = Some(CaptionMotion::preset(CaptionMotionStyle::Pop, ms(2000)));
    for curve in cue.visual_curves_mut() {
        curve.shift(ms(-500));
    }
    cue.start = ms(1500);
    // A second Pop cue split 0.15 s into its entrance: the tail continues at half
    // progress, the head ends before its entrance settles.
    let head = project
        .timeline
        .captions
        .add(ms(5000), ms(7000), "Split words".into());
    project.timeline.captions.cue_mut(head).unwrap().motion =
        Some(CaptionMotion::preset(CaptionMotionStyle::Pop, ms(2000)));
    project.timeline.captions.split_at(ms(5150));
    let tail = project
        .timeline
        .captions
        .cues
        .iter()
        .find(|cue| cue.start == ms(5150))
        .unwrap()
        .id;
    project.timeline.validate().unwrap();

    for (id, start) in [(trimmed, 1.0), (tail, 0.5)] {
        let mut app = app_with(&ctx, project.clone(), id);
        let before = motion(&app, id).unwrap();
        let length = length(&app, id);
        assert_eq!(before.progress_at(Time::ZERO), start);
        assert!(!before.has_exit(length));
        assert!(exit_enabled(&app, id, true));
        assert!(set_exit(&mut app, id, true));
        let after = motion(&app, id).unwrap();
        assert!(after.has_exit(length));
        assert_eq!(after.progress_at(Time::ZERO), start, "the entrance stays");
        // Every sample before the matching 0.3 s exit is unchanged.
        let exit = length - CaptionMotionStyle::Pop.default_duration();
        let mut local = Time::ZERO;
        while local <= exit {
            assert_eq!(after.progress_at(local), before.progress_at(local));
            local += ms(10);
        }
        assert_eq!(after.progress_at(length), 0.0);
        let mut expected = project.clone();
        expected.timeline.captions.cue_mut(id).unwrap().motion = Some(after.clone());
        assert_eq!(app.root_project(), &expected, "only the motion changes");
        assert_eq!(
            app.doc.editor.undo_label(),
            Some(tr("cap-motion-exit").as_str())
        );
        assert!(app.doc.editor.undo());
        assert_eq!(app.root_project(), &project);
        assert!(!app.doc.editor.can_undo(), "one step");
        assert!(app.doc.editor.redo());

        // Turning it off gives the kept curve back exactly, as one more step.
        assert!(set_exit(&mut app, id, false));
        assert_eq!(motion(&app, id), Some(before.clone()));
        assert!(!set_exit(&mut app, id, false), "no change, no step");
        assert!(app.doc.editor.undo());
        assert_eq!(app.root_project(), &expected);

        // An explicit duration authors a fresh entrance from the cue's start.
        set_duration(&mut app, id, ms(500));
        app.finish_live_edit();
        assert_eq!(
            motion(&app, id),
            Some(CaptionMotion::new(
                CaptionMotionStyle::Pop,
                length,
                ms(500),
                true
            ))
        );
    }

    // The head ends inside its entrance: an exit would cut into it, so the toggle
    // is unavailable and changes nothing.
    let mut app = app_with(&ctx, project.clone(), head);
    assert!(!exit_enabled(&app, head, true));
    assert!(!set_exit(&mut app, head, true));
    assert_eq!(app.root_project(), &project);
    assert!(!app.doc.editor.can_undo());
}

#[test]
fn palette_motion_commands_are_one_step_and_refuse_without_change() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let ctx = egui::Context::default();
    let (before, id) = project();
    let mut app = app_with(&ctx, before.clone(), id);
    assert!(!command("caption.motion.clear").enabled(&app));
    let grow = command("caption.motion.grow");
    assert!(grow.enabled(&app));
    grow.execute(&mut app, &ctx);
    assert_eq!(
        motion(&app, id),
        Some(CaptionMotion::preset(CaptionMotionStyle::Grow, ms(2000)))
    );
    let step = app.doc.editor.undo_id();
    assert!(
        !grow.enabled(&app),
        "the current style is not offered again"
    );
    grow.execute(&mut app, &ctx);
    assert_eq!(app.doc.editor.undo_id(), step);
    let rise = command("caption.motion.rise");
    assert!(rise.enabled(&app));
    rise.execute(&mut app, &ctx);
    assert_eq!(motion(&app, id).unwrap().style, CaptionMotionStyle::Rise);
    let clear = command("caption.motion.clear");
    assert!(clear.enabled(&app));
    clear.execute(&mut app, &ctx);
    assert_eq!(app.root_project(), &before);
    for _ in 0..3 {
        assert!(app.doc.editor.undo());
    }
    assert_eq!(app.root_project(), &before);
    assert!(!app.doc.editor.can_undo(), "three commands, three steps");
    // Without a selected cue no motion command is offered.
    captions::select(&mut app, None);
    for style in ["pop", "grow", "bounce", "rise", "clear"] {
        assert!(!command(&format!("caption.motion.{style}")).enabled(&app));
    }
}

#[test]
fn motion_is_read_only_in_a_group_on_a_locked_track() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut child = Timeline::with_tracks(1);
    let cue = child.captions.add(ms(100), ms(900), "Local".into());
    child.captions.cue_mut(cue).unwrap().motion =
        Some(CaptionMotion::preset(CaptionMotionStyle::Pop, ms(800)));
    child
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(1000),
                ClipSource::Color([20, 40, 60, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let mut project = Project::default();
    let group = project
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
    let mut h = Harness::builder()
        .with_size(egui::vec2(520.0, 1000.0))
        .build_ui_state(
            move |ui, state: &mut Option<EditorApp>| {
                let app = state.get_or_insert_with(|| {
                    let mut app = EditorApp::new_without_playback(
                        ui.ctx(),
                        crate::app::tests::settings(),
                        None,
                        None,
                    );
                    app.doc = Document::new(project.clone(), None);
                    crate::ui::groups::open(&mut app, group);
                    captions::select(&mut app, Some(cue));
                    app
                });
                let palette = crate::theme::Palette::of(ui);
                captions::show(ui, app, &palette);
            },
            None,
        );
    h.run_steps(3);
    assert!(!app(&mut h).is_focused_scope_locked());
    assert!(command("caption.motion.rise").enabled(app(&mut h)));
    app(&mut h)
        .doc
        .editor
        .apply_root_untracked(|p| p.timeline.tracks[0].locked = true);
    h.run_steps(3);
    let a = app(&mut h);
    assert!(a.is_focused_scope_locked());
    assert_eq!(a.doc.editor.path().to_vec(), vec![group]);
    let before = a.root_project().clone();
    for id in ["pop", "grow", "bounce", "rise", "clear"] {
        assert!(!command(&format!("caption.motion.{id}")).enabled(a), "{id}");
    }
    set_style(a, cue, Some(CaptionMotionStyle::Rise), "refused");
    set_exit(a, cue, true);
    set_duration(a, cue, ms(900));
    a.finish_live_edit();
    assert_eq!(a.root_project(), &before);
    assert!(!a.doc.editor.can_undo());
    for (role, label) in [
        (Role::ComboBox, tr("cap-motion")),
        (Role::CheckBox, tr("cap-motion-exit")),
    ] {
        assert!(
            h.get_by_role_and_label(role, &label)
                .accesskit_node()
                .is_disabled(),
            "{label}"
        );
    }
    h.get_by_role_and_label(Role::ComboBox, &tr("cap-motion"))
        .click();
    h.run_steps(3);
    assert_eq!(app(&mut h).root_project(), &before);
}
