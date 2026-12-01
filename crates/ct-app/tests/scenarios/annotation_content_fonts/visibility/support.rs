use super::*;

pub(super) type Ui = Harness<'static, Option<EditorApp>>;
pub(super) const CJK: &str = "日本語";

pub(super) fn fresh() -> Ui {
    host_fonts();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    app(&mut h).settings.show_tools = false;
    app(&mut h).settings.show_properties = false;
    demand(
        &h,
        false,
        "fresh English editor has no optional CJK fallback",
    );
    h
}

pub(super) fn ascii_clip(h: &mut Ui, start: Time, duration: Time) -> ClipId {
    let id = app(h)
        .add_annotation(Annotation::text("ASCII geometry"), Some(0), start)
        .unwrap();
    app(h)
        .edit("Generated annotation duration", |project| {
            let at = project.timeline.find(id).unwrap();
            project.timeline.tracks[at.track].clips[at.index].duration = duration;
            Ok(())
        })
        .unwrap();
    app(h).settings.show_properties = false;
    app(h).state.selection.clear();
    app(h).state.playhead = Time::ZERO;
    // Consume the real first-insertion request_fit before explicit geometry.
    h.run_idle();
    view(h, 120.0, 0.0);
    id
}

pub(super) fn view(h: &mut Ui, zoom: f32, scroll: f32) {
    app(h).state.timeline.pixels_per_second = zoom;
    app(h).state.timeline.scroll_seconds = scroll;
    h.hover_at(egui::pos2(10.0, 10.0));
    h.run_idle();
}

pub(super) fn text(h: &mut Ui, id: ClipId, value: &str, name: Option<&str>) {
    app(h)
        .edit("Generated annotation text setup", |project| {
            let at = project.timeline.find(id).unwrap();
            let clip = &mut project.timeline.tracks[at.track].clips[at.index];
            let ClipSource::Annotation(annotation) = &mut clip.source else {
                unreachable!()
            };
            annotation.text.as_mut().unwrap().text = value.to_owned();
            clip.name = name.map(str::to_owned);
            Ok(())
        })
        .unwrap();
}

pub(super) fn label(name: &str) -> String {
    ct_i18n::tr_args("timeline-clip-name", &[("name", name.into())])
}

pub(super) fn demand(h: &Ui, expected: bool, reason: &str) {
    let covered = h.ctx.fonts_mut(|fonts| {
        CJK.chars()
            .all(|ch| fonts.has_glyph(&FontId::proportional(14.0), ch))
    });
    assert_eq!(covered, expected, "{reason}");
    assert_eq!(ct_i18n::language(), Language::English);
}

pub(super) fn regions(h: &Ui, expected: &str) -> Vec<(Rect, Rect)> {
    fn visit(shape: &Shape, clip: Rect, expected: &str, out: &mut Vec<(Rect, Rect)>) {
        match shape {
            Shape::Text(text) if text.galley.job.text == expected => {
                out.push((shape.visual_bounding_rect(), clip));
            }
            Shape::Vec(shapes) => {
                for shape in shapes {
                    visit(shape, clip, expected, out);
                }
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    for shape in &h.output().shapes {
        visit(&shape.shape, shape.clip_rect, expected, &mut found);
    }
    found
}

pub(super) fn visible(h: &Ui, expected: &str) -> Vec<(Rect, Rect)> {
    regions(h, expected)
        .into_iter()
        .filter(|(bounds, clip)| {
            bounds
                .intersect(*clip)
                .intersect(h.ctx.viewport_rect())
                .is_positive()
        })
        .collect()
}

pub(super) fn settle(h: &mut Ui) {
    h.run_idle();
    h.step();
    h.run_idle();
}
