//! The real result panel retains virtual-row geometry in a narrow drawer.
use super::*;

#[test]
fn long_result_labels_keep_fixed_row_height_and_full_accessible_text() {
    let fixture = fixture::Fixture::new();
    let (ctx, mut app) = setup(&fixture);
    app.edit("Move generated clip", |project| {
        project.timeline.tracks[0].clips[0].start = Time::from_seconds(360_000.0);
        Ok(())
    });
    ready(&mut app, &ctx);
    let labels: Vec<_> = app
        .silence_review
        .ranges()
        .iter()
        .map(|range| {
            ct_i18n::tr!(
                "silence-select-range",
                start = range.start.clock(),
                end = range.end.clock()
            )
        })
        .collect();
    assert_eq!(labels.len(), 2);
    assert!(labels.iter().all(|label| label.contains("100:")));
    ctx.enable_accesskit();
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(120.0, 600.0),
            )),
            ..Default::default()
        },
        |ui| {
            ui.set_width(120.0);
            crate::silence_review::results::show(ui, &mut app);
        },
    );
    output.textures_delta.clear();
    let tree = output
        .platform_output
        .accesskit_update
        .expect("actual accessible result panel");
    let mut bounds = Vec::new();
    for label in labels {
        let node = tree
            .nodes
            .iter()
            .find_map(|(_, node)| {
                (node.role() == egui::accesskit::Role::Button
                    && node.label() == Some(label.as_str()))
                .then_some(node)
            })
            .expect("complete time range remains accessible even when visual text is truncated");
        let rect = node.bounds().expect("actual result button bounds");
        assert!(
            (rect.height() - 26.0).abs() < 0.01,
            "wrapped virtual row: {rect:?}"
        );
        assert!(
            rect.width() <= 120.01,
            "result exceeds narrow drawer: {rect:?}"
        );
        bounds.push(rect);
    }
    assert!(bounds[1].y0 >= bounds[0].y1, "result rows must not overlap");
}
