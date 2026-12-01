//! Hidden text does not prime optional fonts; actual visible reveal does.
use super::*;

#[path = "hidden_fonts/checks.rs"]
mod checks;
use checks::{clip_of, glyphs, host, wheel};

pub(super) fn clipped_lane_label() {
    host();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    glyphs(&h, false, "fresh Latin editor prerequisite");
    ct_app::ui::captions::import_text(
        app(&mut h),
        "WEBVTT\n\n00:00:00.000 --> 00:03:20.000\n日本語\n\n",
        CaptionFormat::WebVtt,
    )
    .unwrap();
    ct_app::ui::captions::select(app(&mut h), None);
    app(&mut h).settings.show_tools = false;
    app(&mut h).state.active_tool = Tool::Media;
    app(&mut h).state.timeline.pixels_per_second = 120.0;
    app(&mut h).state.timeline.scroll_seconds = 100.0;
    let before = Snapshot::take(&mut h);
    h.run_idle();
    let label = format!("{}: 日本語", tr("cap-cue"));
    let body = h.get_by_role_and_label(Role::Button, &label).rect();
    assert!(
        body.is_positive() && h.ctx.viewport_rect().intersects(body),
        "long cue body must remain visible and interactive"
    );
    assert!(
        h.output().shapes.iter().all(|shape| {
            !matches!(&shape.shape, egui::epaint::Shape::Text(text)
            if text.galley.job.text == "日本語"
            && shape.clip_rect.intersect(shape.shape.visual_bounding_rect()).is_positive())
        }),
        "the cue's short label must be entirely outside its actual clip"
    );
    glyphs(
        &h,
        false,
        "an offscreen long-cue label must not load optional fonts",
    );
    before.assert_same(&mut h);
    app(&mut h).state.timeline.scroll_seconds = 0.0;
    h.step();
    h.run_idle();
    glyphs(
        &h,
        true,
        "revealing the same long-cue label loads its glyphs",
    );
    before.assert_same(&mut h);
}

pub(super) fn overscan() {
    host();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    glyphs(&h, false, "fresh Latin editor prerequisite");
    let fixture = Fixture::install(&mut h);
    glyphs(
        &h,
        false,
        "import and ordinary paint leave offscreen content unloaded",
    );
    let original_project = app(&mut h).root_project().clone();
    let original_text = fixture.cue(&mut h, TARGET).text;
    let target = fixture.ids[TARGET];
    // Establish the actual clipped geometry while this row is still ASCII. A
    // small fractional pitch discrepancy must never prime the font beforehand.
    app(&mut h)
        .edit("Generated ASCII overscan setup", |project| {
            project.timeline.captions.cue_mut(target).unwrap().text =
                "ASCII overscan control".into();
            Ok(())
        })
        .unwrap();
    h.run_idle();
    glyphs(
        &h,
        false,
        "ASCII geometry setup leaves optional fonts unloaded",
    );
    let first_label = fixture.row_label(&mut h, 0);
    let second_label = fixture.row_label(&mut h, 1);
    let first = painted_row(&h, &first_label).unwrap();
    let second = painted_row(&h, &second_label).unwrap();
    let clip = clip_of(&h, &first_label);
    let pitch = second.top() - first.top();
    assert!(pitch > first.height() && clip.contains_rect(first.shrink(0.5)));
    // Derive the offset from actual row geometry. The extra virtual row is
    // allocated immediately below the clip, rather than guessed by screen size.
    let offset = first.top() + TARGET as f32 * pitch - (clip.bottom() + 1.0);
    assert!(offset > 0.0);
    wheel(&mut h, first.center(), -offset);
    let ascii_label = fixture.row_label(&mut h, TARGET);
    // Physical-pixel rounding over many virtual rows need not equal the first
    // two measured rows exactly. Correct from the actual allocated target.
    for _ in 0..4 {
        let row = h.get_by_role_and_label(Role::Button, &ascii_label).rect();
        if row.top() >= clip.bottom() && row.top() < clip.bottom() + pitch {
            break;
        }
        wheel(&mut h, clip.center(), clip.bottom() + 1.0 - row.top());
    }
    let row = h.get_by_role_and_label(Role::Button, &ascii_label).rect();
    assert!(
        row.top() >= clip.bottom() && row.top() < clip.bottom() + pitch,
        "fixture must reach an allocated, fully clipped overscan row: {row:?}, {clip:?}"
    );
    assert!(!clip.intersects(row));
    glyphs(&h, false, "no CJK has been exposed during geometry setup");
    app(&mut h)
        .edit("Restore generated hidden CJK", |project| {
            project.timeline.captions.cue_mut(target).unwrap().text = original_text;
            Ok(())
        })
        .unwrap();
    let before = Snapshot::take(&mut h);
    h.run_idle();
    assert!(app(&mut h).root_project() == &original_project);
    let label = fixture.row_label(&mut h, TARGET);
    let row = h.get_by_role_and_label(Role::Button, &label).rect();
    assert!(row.top() >= clip.bottom() && row.top() < clip.bottom() + pitch);
    assert!(!clip.intersects(row));
    assert!(painted_row(&h, &label).is_none());
    glyphs(
        &h,
        false,
        "fully clipped overscan must not request optional fonts",
    );
    fixture.assert_import(&mut h);
    before.assert_same(&mut h);

    wheel(&mut h, clip.center(), -2.0 * pitch);
    assert!(
        painted_row(&h, &label).is_some(),
        "the same row is now really visible"
    );
    h.step();
    h.run_idle();
    glyphs(
        &h,
        true,
        "visible list reveal must load the installed glyphs",
    );
    assert_eq!(
        app(&mut h).state.timeline.captions.selected,
        Some(fixture.ids[0])
    );
    fixture.assert_import(&mut h);
    before.assert_same(&mut h);
}

pub(super) fn clipped_editor() {
    host();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    glyphs(&h, false, "fresh Latin editor prerequisite");
    let fixture = Fixture::install(&mut h);
    glyphs(
        &h,
        false,
        "import and ordinary paint leave offscreen content unloaded",
    );
    let before = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    let unselected = fixture.ids[1];
    app(&mut h)
        .edit("Generated hidden second line", |project| {
            project
                .timeline
                .captions
                .cue_mut(unselected)
                .unwrap()
                .text
                .push_str("\n日本語");
            Ok(())
        })
        .unwrap();
    glyphs(&h, false, "a model edit alone must not load UI fonts");
    h.run_idle();
    assert_eq!(
        app(&mut h).state.timeline.captions.selected,
        Some(fixture.ids[0])
    );
    let unselected_row = fixture.row_label(&mut h, 1);
    assert!(painted_row(&h, &unselected_row).is_some());
    glyphs(
        &h,
        false,
        "an unselected cue's undisplayed second line stays unloaded",
    );
    let after_unselected = app(&mut h).root_project().clone();

    let delete = ct_app::ui::captions::commands::Command::Delete.label();
    h.get_by_role_and_label(Role::Button, &delete)
        .scroll_to_me();
    h.run_idle();
    let clip = clip_of(&h, &delete);
    let text_name = tr("cap-text");
    let text_rect = h.get_by_label(&text_name).rect();
    assert!(
        text_rect.bottom() <= clip.top(),
        "fixture must fully scroll the actual editor above its properties clip: {text_rect:?}, {clip:?}"
    );
    assert!(!clip.intersects(text_rect));
    let selected = fixture.ids[0];
    app(&mut h)
        .edit("Generated clipped editor content", |project| {
            project
                .timeline
                .captions
                .cue_mut(selected)
                .unwrap()
                .text
                .push_str("\n日本語");
            Ok(())
        })
        .unwrap();
    glyphs(
        &h,
        false,
        "the selected hidden text mutation itself stays lazy",
    );
    let hidden = Snapshot::take(&mut h);
    h.run_idle();
    let text_rect = h.get_by_label(&text_name).rect();
    let clip = clip_of(&h, &delete);
    assert!(text_rect.bottom() <= clip.top() && !clip.intersects(text_rect));
    glyphs(
        &h,
        false,
        "a fully clipped selected textarea stays unloaded",
    );
    hidden.assert_same(&mut h);

    h.get_by_label(&text_name).scroll_to_me();
    h.run_idle();
    h.step();
    h.run_idle();
    let text_rect = h.get_by_label(&text_name).rect();
    assert!(
        clip.contains_rect(text_rect.shrink(0.5)),
        "the actual textarea must now be visible"
    );
    glyphs(
        &h,
        true,
        "actual textarea reveal loads the installed glyphs",
    );
    hidden.assert_same(&mut h);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert!(app(&mut h).root_project() == &after_unselected);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert!(app(&mut h).root_project() == &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    fixture.assert_import(&mut h);
}
