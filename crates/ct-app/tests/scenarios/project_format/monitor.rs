//! Real raw-input hook, dialog button and GPU output from generated display data.
use super::*;
use ct_app::project_format;
use ct_i18n::tr;
use egui::accesskit::Role;
use egui::{Event, PointerButton, Rect, ViewportId, pos2, vec2};

#[derive(Clone, Copy)]
struct Display {
    size: Option<[u32; 2]>,
    native_scale: f32,
}

impl Display {
    const ULTRAWIDE: Self = Self {
        size: Some([3440, 1440]),
        native_scale: 1.5,
    };

    /// kittest's UI and eframe builders both omit App::raw_input_hook. Deliver
    /// that real hook before exactly one frame, with no queued kittest events.
    fn frame(self, h: &mut Harness<'static, Option<EditorApp>>, event: Option<Event>) {
        let ctx = h.ctx.clone();
        let scale = self.native_scale * ctx.zoom_factor();
        let mut raw = h.input().clone();
        raw.viewport_id = ViewportId::ROOT;
        raw.screen_rect = Some(Rect::from_min_size(
            pos2(0.0, 0.0),
            vec2(2200.0, 1300.0) / scale,
        ));
        let viewport = raw.viewports.entry(ViewportId::ROOT).or_default();
        viewport.native_pixels_per_point = Some(self.native_scale);
        viewport.monitor_size = self.size.map(|[w, h]| vec2(w as f32, h as f32) / scale);
        // Positionless backend data is sufficient for the monitor feature.
        viewport.inner_rect = None;
        viewport.outer_rect = None;
        if let Some(event) = event {
            raw.events.push(event);
        }
        <EditorApp as eframe::App>::raw_input_hook(app(h), &ctx, &mut raw);
        *h.input_mut() = raw;
        let before = ctx.cumulative_frame_nr_for(ViewportId::ROOT);
        h.step();
        assert_eq!(
            ctx.cumulative_frame_nr_for(ViewportId::ROOT),
            before + 1,
            "each synthetic frame needs its own preceding backend observation"
        );
    }

    fn settle(self, h: &mut Harness<'static, Option<EditorApp>>) {
        for _ in 0..6 {
            self.frame(h, None);
        }
    }

    fn click(self, h: &mut Harness<'static, Option<EditorApp>>, key: &str) {
        let point = h
            .get_by_role_and_label(Role::Button, &tr(key))
            .rect()
            .center();
        // Do not use Node::click(): its three queued events would run three
        // frames inside one Harness::step, without fresh hooks between them.
        self.frame(h, Some(Event::PointerMoved(point)));
        for pressed in [true, false] {
            self.frame(
                h,
                Some(Event::PointerButton {
                    pos: point,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                }),
            );
        }
        self.settle(h);
    }
}

pub fn flow() {
    // The shared builder's bootstrap frame only creates the app. All frames
    // below receive the actual raw-input hook; no native screen is queried.
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.ctx.set_zoom_factor(1.25);
    Display::ULTRAWIDE.settle(&mut h);
    assert_eq!(h.ctx.zoom_factor(), 1.25);
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let display = Display::ULTRAWIDE;
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        display.settle(&mut h);
        let before = app(&mut h).root_project().clone();
        let history = app(&mut h).doc.editor.undo_id();
        project_format::open(app(&mut h));
        display.settle(&mut h);
        assert!(
            !h.get_by_role_and_label(Role::Button, &tr("project-format-use-monitor"))
                .accesskit_node()
                .is_disabled()
        );
        display.click(&mut h, "project-format-use-monitor");
        let draft = app(&mut h).state.project_format.draft.unwrap();
        assert_eq!(draft.canvas, [3440, 1440]);
        assert_eq!(draft.frame_rate, before.settings.frame_rate);
        assert_eq!(
            app(&mut h).root_project(),
            &before,
            "monitor choice is only a draft"
        );
        assert_eq!(app(&mut h).doc.editor.undo_id(), history);
        screenshot(&mut h, &format!("phase13-project-format-monitor-{suffix}"));
        display.click(&mut h, "project-format-apply");
        let changed = app(&mut h).root_project().clone();
        assert_eq!(changed.settings.canvas, [3440, 1440]);
        assert_eq!(changed.settings.frame_rate, before.settings.frame_rate);
        assert_eq!(changed.timeline, before.timeline);
        assert_eq!(changed.required_version(), before.required_version());
        app(&mut h).state.run(Action::Undo);
        display.settle(&mut h);
        assert_eq!(
            app(&mut h).root_project(),
            &before,
            "monitor Apply is one Undo"
        );
        assert_eq!(app(&mut h).doc.editor.undo_id(), history);
        app(&mut h).state.run(Action::Redo);
        display.settle(&mut h);
        assert_eq!(app(&mut h).root_project(), &changed);

        project_format::open(app(&mut h));
        display.settle(&mut h);
        let second = Display {
            size: Some([2560, 1600]),
            native_scale: 1.0,
        };
        second.settle(&mut h);
        second.click(&mut h, "project-format-use-monitor");
        assert_eq!(
            app(&mut h).state.project_format.draft.unwrap().canvas,
            [2560, 1600],
            "a new editor monitor replaces the old observation"
        );
        assert_eq!(app(&mut h).root_project(), &changed);
        second.click(&mut h, "project-format-cancel");
        assert_eq!(app(&mut h).root_project(), &changed);

        project_format::open(app(&mut h));
        let unknown = Display {
            size: None,
            native_scale: 1.0,
        };
        unknown.settle(&mut h);
        assert!(
            h.get_by_role_and_label(Role::Button, &tr("project-format-use-monitor"))
                .accesskit_node()
                .is_disabled()
        );
        unknown.click(&mut h, "project-format-use-monitor");
        assert_eq!(
            app(&mut h).state.project_format.draft.unwrap().canvas,
            [3440, 1440],
            "missing input cannot reuse the previous monitor size"
        );
        unknown.click(&mut h, "project-format-cancel");
        assert_eq!(app(&mut h).root_project(), &changed);
        app(&mut h).state.run(Action::Undo);
        display.settle(&mut h);
        assert_eq!(app(&mut h).root_project(), &before);
        assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    }
    let ctx = h.ctx.clone();
    app(&mut h).set_language(&ctx, Some(Language::English));
    Display::ULTRAWIDE.settle(&mut h);
}
