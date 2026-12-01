//! Alignment changes preserve the complete cue/project except one stored field.
use super::*;
use ct_model::annotation::{HAlign, VAlign};

fn alignment(caption: CaptionId, value: CaptionAlignment) -> Edit {
    Edit::SetCaptionAlignment {
        caption: U64(caption.0),
        alignment: value,
    }
}
#[test]
fn alignment_noop_mixed_rollback_one_undo_and_all_style_metadata_remain_exact() {
    let mut f = Fixture::new();
    f.app.doc.editor.apply_untracked(|project| {
        let style = &mut project.timeline.captions.cue_mut(f.caption).unwrap().style;
        style.text.font = "Segoe UI".into();
        style.text.align = HAlign::Left;
        style.text.valign = VAlign::Top;
        style.text.italic = true;
        style.text.padding = 19.0;
        style.text.line_height = 1.1;
        style.text.color = [21, 34, 55, 89];
        style.background = Some([17, 19, 23, 0]);
        style.margin = 27.0;
    });
    let before = snapshot(&f.app);
    assert!(
        !apply(
            &mut f.app,
            &[alignment(f.caption, CaptionAlignment::Left)],
            "Equal stored alignment"
        )
        .unwrap()
        .changed
    );
    assert_eq!(snapshot(&f.app), before);
    let failure = apply(
        &mut f.app,
        &[
            Edit::RenameClip {
                clip: U64(f.first.0),
                name: Some("Rolled back name".into()),
            },
            alignment(f.caption, CaptionAlignment::Right),
            alignment(CaptionId(u64::MAX), CaptionAlignment::Center),
        ],
        "Mixed alignment rollback",
    )
    .err()
    .unwrap();
    assert_eq!((failure.code, failure.operation), (Code::NotFound, Some(2)));
    assert_eq!(snapshot(&f.app), before);
    let changed = apply(
        &mut f.app,
        &[alignment(f.caption, CaptionAlignment::Right)],
        "Only horizontal alignment",
    )
    .unwrap();
    assert!(changed.changed);
    assert_eq!(
        changed.operations,
        vec![EditResult::SetCaptionAlignment {
            caption: U64(f.caption.0)
        }]
    );
    let mut expected = before.project.clone();
    expected
        .timeline
        .captions
        .cue_mut(f.caption)
        .unwrap()
        .style
        .text
        .align = HAlign::Right;
    assert_eq!(
        f.app.root_project(),
        &expected,
        "other styles/colors/valign/font/metadata/curves/source/IDs unchanged"
    );
    let after = snapshot(&f.app);
    assert!(
        !apply(
            &mut f.app,
            &[alignment(f.caption, CaptionAlignment::Right)],
            "Equal right"
        )
        .unwrap()
        .changed
    );
    assert_eq!(snapshot(&f.app), after);
    assert!(f.app.doc.editor.undo());
    assert_eq!(f.app.root_project(), &before.project);
    assert!(!f.app.doc.editor.can_undo());
    let undone = snapshot(&f.app);
    assert!(
        !apply(
            &mut f.app,
            &[alignment(f.caption, CaptionAlignment::Left)],
            "Equal left after Undo"
        )
        .unwrap()
        .changed
    );
    assert_eq!(snapshot(&f.app), undone, "true no-op retains Redo");
    assert!(f.app.doc.editor.redo());
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(f.app.state.selection, before.selected);
    assert_eq!(f.app.state.timeline.captions.selected, before.cue);
    assert_eq!(
        (f.app.state.playhead, f.app.state.timeline.range),
        (before.playhead, before.range)
    );
    let saved = f.directory.path().join("caption-alignment.ctproj");
    f.app.doc.save_as(&saved).unwrap();
    assert_eq!(Document::open(&saved).unwrap().root_project(), &expected);
    assert!(
        Capabilities::default()
            .batch_edits
            .iter()
            .any(|op| op == "set_caption_alignment")
    );
    f.source_unchanged();
}
