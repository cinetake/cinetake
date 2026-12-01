//! Marked virtual rows retain usable geometry and their complete accessible name.
use super::*;

#[test]
fn marked_long_time_rows_stay_inside_a_narrow_drawer_with_clickable_buttons() {
    let fixture = fixture::BatchFixture::new();
    let (ctx, mut app) = setup(&fixture);
    app.edit("Move generated batch source", |project| {
        project.timeline.tracks[0].clips[0].start = Time::from_seconds(360_000.0);
        Ok(())
    });
    super::super::ready(&mut app, &ctx);
    select(&mut app, 0);
    mark_current(&mut app).unwrap();
    assert_eq!(marked_count(&app), 1);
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
    assert_eq!(labels.len(), 3);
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
        .expect("real result panel accessibility");
    let included = ct_i18n::tr("silence-batch-included");
    assert!(
        tree.nodes.iter().any(|(_, node)| {
            node.role() == egui::accesskit::Role::Label && node.value() == Some(included.as_str())
        }),
        "included state remains accessible"
    );
    let mut prior_end = None;
    for label in labels {
        let node = tree
            .nodes
            .iter()
            .find_map(|(_, node)| {
                (node.role() == egui::accesskit::Role::Button
                    && node.label() == Some(label.as_str()))
                .then_some(node)
            })
            .expect("the full time range remains the result button name");
        let rect = node.bounds().expect("real result button bounds");
        assert!(
            (rect.height() - 26.0).abs() < 0.01,
            "virtual row height changed: {rect:?}"
        );
        assert!(
            rect.width() > 8.0 && rect.x0 >= -0.01 && rect.x1 <= 120.01,
            "marked row button is clipped or unusable: {rect:?}"
        );
        if let Some(end) = prior_end {
            assert!(rect.y0 >= end, "rows overlap");
        }
        prior_end = Some(rect.y1);
    }
}
