//! The spectrum style controls in the annotation properties: each choice is one
//! undo step, a repeated choice records nothing, locked tracks disable them, and
//! saved projects keep the style (format 48 only while a style is used).

use crate::app::tests::{TestHarness, app, harness};
use crate::document::Document;
use ct_model::annotation::{SpectrumInnerRadius, SpectrumStyle};
use ct_model::{Annotation, ClipId, ClipSource, Time};
use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};

fn style(h: &mut TestHarness, id: ClipId) -> SpectrumStyle {
    match &app(h).project().timeline.clip(id).unwrap().source {
        ClipSource::Annotation(annotation) => annotation.spectrum_style,
        _ => panic!("spectrum"),
    }
}

/// A selected bar spectrum from 0 on the lowest track.
fn spectrum_clip(h: &mut TestHarness) -> ClipId {
    let mut spectrum = Annotation::audio_spectrum();
    spectrum.style.fill = Some([235, 60, 160, 255]);
    let a = app(h);
    let id = a.add_annotation(spectrum, Some(0), Time::ZERO).unwrap();
    a.state.selection = vec![id];
    h.run();
    id
}

/// Opens the combo box labelled `combo` and picks `option` in its popup (other
/// panels may show a button with the same name, e.g. the "Radial" background).
fn choose(h: &mut TestHarness, combo: &str, option: &str) {
    h.get_by_role_and_label(Role::ComboBox, combo)
        .scroll_to_me();
    h.run();
    let below = h.get_by_role_and_label(Role::ComboBox, combo).rect();
    h.get_by_role_and_label(Role::ComboBox, combo).click();
    h.run();
    h.get_all_by_role_and_label(Role::Button, option)
        .min_by(|a, b| {
            let distance = |node: &egui_kittest::Node<'_>| {
                node.rect().left_top().distance(below.left_bottom())
            };
            distance(a).total_cmp(&distance(b))
        })
        .expect("option in the popup")
        .click();
    h.run();
}

/// Checks that the last change was one undo step (`before` is the id before it):
/// Undo restores `previous`, Redo restores `changed`.
fn one_step(
    h: &mut TestHarness,
    id: ClipId,
    before: Option<u64>,
    previous: SpectrumStyle,
    changed: SpectrumStyle,
) {
    assert_eq!(style(h, id), changed);
    let a = app(h);
    a.finish_live_edit();
    assert!(a.doc.editor.undo());
    assert_eq!(a.doc.editor.undo_id(), before, "one step");
    assert_eq!(style(h, id), previous);
    assert!(app(h).doc.editor.redo());
    h.run();
    assert_eq!(style(h, id), changed);
}

/// Saves the project and opens the file again as a new document.
fn saved_and_reopened(
    h: &mut TestHarness,
    name: &str,
    version: u32,
) -> (tempfile::TempDir, Document) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    assert!(app(h).save_to(&path));
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(&format!("\"version\": {version},")), "{text}");
    assert_eq!(text.contains("spectrum_style"), version == 48, "{text}");
    let document = Document::open(&path).unwrap();
    (dir, document)
}

#[test]
fn choosing_a_style_and_its_options_is_one_undo_step_each_and_is_saved() {
    let mut h = harness();
    let id = spectrum_clip(&mut h);
    assert_eq!(style(&mut h, id), SpectrumStyle::Bars);

    let before = app(&mut h).doc.editor.undo_id();
    choose(&mut h, "Spectrum style", "Radial");
    assert_eq!(
        app(&mut h).doc.editor.undo_label(),
        Some("Spectrum style: Radial")
    );
    one_step(
        &mut h,
        id,
        before,
        SpectrumStyle::Bars,
        SpectrumStyle::RADIAL,
    );

    // The radial option appears only now; picking the current value records nothing.
    let before = app(&mut h).doc.editor.undo_id();
    choose(&mut h, "Inner radius", "25%");
    let quarter = SpectrumStyle::Radial {
        inner_radius: SpectrumInnerRadius::Quarter,
    };
    one_step(&mut h, id, before, SpectrumStyle::RADIAL, quarter);
    let step = app(&mut h).doc.editor.undo_id();
    choose(&mut h, "Inner radius", "25%");
    choose(&mut h, "Spectrum style", "Radial");
    assert_eq!(app(&mut h).doc.editor.undo_id(), step, "reselection");
    assert_eq!(style(&mut h, id), quarter, "options survive reselection");
    choose(&mut h, "Inner radius", "None");
    assert_eq!(
        style(&mut h, id),
        SpectrumStyle::Radial {
            inner_radius: SpectrumInnerRadius::Zero
        }
    );
    assert!(h.query_by_label("Fill below line").is_none());

    let before = app(&mut h).doc.editor.undo_id();
    let radial = style(&mut h, id);
    choose(&mut h, "Spectrum style", "Line");
    one_step(&mut h, id, before, radial, SpectrumStyle::LINE);
    assert!(
        h.query_by_role_and_label(Role::ComboBox, "Inner radius")
            .is_none()
    );

    let before = app(&mut h).doc.editor.undo_id();
    h.get_by_label("Fill below line").scroll_to_me();
    h.run();
    h.get_by_label("Fill below line").click();
    h.run();
    one_step(
        &mut h,
        id,
        before,
        SpectrumStyle::LINE,
        SpectrumStyle::Line { fill: false },
    );

    let (_dir, reopened) = saved_and_reopened(&mut h, "line.ctproj", 48);
    match &reopened.root_project().timeline.clip(id).unwrap().source {
        ClipSource::Annotation(annotation) => {
            assert_eq!(
                annotation.spectrum_style,
                SpectrumStyle::Line { fill: false }
            )
        }
        _ => panic!("spectrum"),
    }

    // Back to bars: the file is written with the old format again.
    choose(&mut h, "Spectrum style", "Bars");
    assert_eq!(style(&mut h, id), SpectrumStyle::Bars);
    let (_dir, reopened) = saved_and_reopened(&mut h, "bars.ctproj", 14);
    assert_eq!(
        reopened.root_project().timeline,
        app(&mut h).project().timeline
    );
}

#[test]
fn a_locked_track_disables_the_style_controls() {
    let mut h = harness();
    let id = spectrum_clip(&mut h);
    crate::ui::annotations::commands::Command::SetSpectrumStyle(SpectrumStyle::RADIAL)
        .execute(app(&mut h));
    h.run();
    app(&mut h)
        .doc
        .editor
        .apply_untracked(|project| project.timeline.tracks[0].locked = true);
    h.run();
    let undo = app(&mut h).doc.editor.undo_id();
    for combo in ["Spectrum style", "Inner radius"] {
        h.get_by_role_and_label(Role::ComboBox, combo)
            .scroll_to_me();
        h.run();
        assert!(
            h.get_by_role_and_label(Role::ComboBox, combo)
                .accesskit_node()
                .is_disabled(),
            "{combo}"
        );
        h.get_by_role_and_label(Role::ComboBox, combo).click();
        h.run();
    }
    assert_eq!(style(&mut h, id), SpectrumStyle::RADIAL);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
}
