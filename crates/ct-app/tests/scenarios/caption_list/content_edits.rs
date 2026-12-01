//! Real text/paste gestures after a late ASCII row is selected through the lane.
use super::*;

#[path = "content_edits/checks.rs"]
mod checks;
use checks::{edited, history, host_fonts};

const LATE: usize = TARGET + 8;
const TYPED: &str = "Late editable caption\n日本語";
const PASTED: &str = "Pasted editable caption\n漢字 カナ 한글";

pub(super) fn run() {
    host_fonts();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let mut h = harness_with_playback(language, ThemeChoice::Dark, false);
        h.run_idle();
        let fixture = Fixture::install(&mut h);
        let before = app(&mut h).root_project().clone();
        let undo = app(&mut h).doc.editor.undo_id();
        let original = fixture.cue(&mut h, LATE);
        assert!(original.text.is_ascii());
        let row = fixture.row_label(&mut h, LATE);
        assert!(painted_row(&h, &row).is_none());

        // The fixture's earlier Japanese row stays outside both viewports. The
        // selected cue is ASCII until actual text input introduces CJK below.
        focus_lane(&mut h, LATE);
        let lane = fixture.lane_label(&mut h, LATE);
        h.get_by_role_and_label(Role::Button, &lane).click();
        h.run_idle();
        assert_eq!(
            app(&mut h).state.timeline.captions.selected,
            Some(original.id)
        );
        assert!(painted_row(&h, &row).is_some());
        assert!((1..=32).contains(&row_count(&h)));
        fixture.assert_import(&mut h);
        assert!(app(&mut h).root_project() == &before);
        assert_eq!(app(&mut h).doc.editor.undo_id(), undo);

        let name = tr("cap-text");
        h.get_by_label(&name).scroll_to_me();
        h.run_idle();
        assert_eq!(
            h.get_by_label(&name).value().as_deref(),
            Some(original.text.as_str())
        );
        h.get_by_label(&name).click();
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.get_by_label(&name).type_text(TYPED);
        h.run_idle();
        h.step();
        h.run_idle();
        app(&mut h).finish_live_edit();
        let after_typed = edited(&mut h, &before, &original, TYPED, language);
        assert_ne!(app(&mut h).doc.editor.undo_id(), undo);
        history(&mut h, Action::Undo, &before);
        assert_eq!(app(&mut h).doc.editor.undo_id(), undo, "one typing gesture");
        fixture.assert_import(&mut h);
        history(&mut h, Action::Redo, &after_typed);
        edited(&mut h, &before, &original, TYPED, language);
        history(&mut h, Action::Undo, &before);
        assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
        fixture.assert_import(&mut h);

        h.get_by_label(&name).scroll_to_me();
        h.run_idle();
        h.get_by_label(&name).click();
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        // Generated event payload; never read or replace the system clipboard.
        h.event(egui::Event::Paste(PASTED.into()));
        h.run_idle();
        h.step();
        h.run_idle();
        app(&mut h).finish_live_edit();
        let after_paste = edited(&mut h, &before, &original, PASTED, language);
        assert_ne!(app(&mut h).doc.editor.undo_id(), undo);
        screenshot(&mut h, &format!("phase13-caption-content-edit-{suffix}"));
        history(&mut h, Action::Undo, &before);
        assert_eq!(app(&mut h).doc.editor.undo_id(), undo, "one paste gesture");
        fixture.assert_import(&mut h);
        history(&mut h, Action::Redo, &after_paste);
        edited(&mut h, &before, &original, PASTED, language);
        history(&mut h, Action::Undo, &before);
        assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
        fixture.assert_import(&mut h);
    }
}
