//! Required nullable background, strict bytes and two-field-only style updates.
use super::*;

fn colors(id: CaptionId, foreground: [u8; 4], background: CaptionBackground) -> Edit {
    Edit::SetCaptionColors {
        caption: U64(id.0),
        foreground,
        background,
    }
}

#[test]
fn caption_colors_require_explicit_background_strict_rgba_noops_and_atomic_metadata_preservation() {
    let mut f = Fixture::new();
    f.app.doc.editor.apply_untracked(|project| {
        let style = &mut project.timeline.captions.cue_mut(f.caption).unwrap().style;
        style.text.italic = true;
        style.text.padding = 19.0;
        style.text.line_height = 1.1;
        style.text.align = ct_model::annotation::HAlign::Left;
        style.margin = 27.0;
    });
    let before = snapshot(&f.app);
    let valid = json!({"edit":"set_caption_colors","caption":"18446744073709551615","foreground":[1,2,3,4],"background":null});
    let parsed: Edit = serde_json::from_value(valid.clone()).unwrap();
    assert_eq!(serde_json::to_value(parsed).unwrap(), valid);
    let transparent = json!({"edit":"set_caption_colors","caption":"1","foreground":[255,0,255,0],"background":[17,19,23,0]});
    let parsed: Edit = serde_json::from_value(transparent.clone()).unwrap();
    assert!(matches!(
        &parsed,
        Edit::SetCaptionColors {
            background: CaptionBackground::Rgba([17, 19, 23, 0]),
            ..
        }
    ));
    assert_eq!(serde_json::to_value(parsed).unwrap(), transparent);
    for invalid in [
        json!({"edit":"set_caption_colors","caption":"1","foreground":[1,2,3,4]}),
        json!({"edit":"set_caption_colors","caption":1,"foreground":[1,2,3,4],"background":null}),
        json!({"edit":"set_caption_colors","caption":"01","foreground":[1,2,3,4],"background":null}),
        json!({"edit":"set_caption_colors","caption":"1","foreground":null,"background":null}),
        json!({"edit":"set_caption_colors","caption":"1","foreground":[1,2,3],"background":null}),
        json!({"edit":"set_caption_colors","caption":"1","foreground":[1,2,3,4,5],"background":null}),
        json!({"edit":"set_caption_colors","caption":"1","foreground":[256,2,3,4],"background":null}),
        json!({"edit":"set_caption_colors","caption":"1","foreground":[-1,2,3,4],"background":null}),
        json!({"edit":"set_caption_colors","caption":"1","foreground":[1.0,2,3,4],"background":null}),
        json!({"edit":"set_caption_colors","caption":"1","foreground":[1,2,3,4],"background":[0,0,0]}),
        json!({"edit":"set_caption_colors","caption":"1","foreground":[1,2,3,4],"background":[0,0,0,256]}),
        json!({"edit":"set_caption_colors","caption":"1","foreground":[1,2,3,4],"background":[0,0,0,0.0]}),
        json!({"edit":"set_caption_colors","caption":"1","foreground":[1,2,3,4],"background":{"rgba":[0,0,0,0]}}),
        json!({"edit":"set_caption_colors","caption":"1","foreground":[1,2,3,4],"background":null,"size":12}),
    ] {
        assert!(serde_json::from_value::<Edit>(invalid).is_err());
    }
    let style = &before
        .project
        .timeline
        .captions
        .cue(f.caption)
        .unwrap()
        .style;
    let same = colors(
        f.caption,
        style.text.color,
        CaptionBackground::Rgba(style.background.unwrap()),
    );
    assert!(!apply(&mut f.app, &[same], "Equal colors").unwrap().changed);
    assert_eq!(snapshot(&f.app), before);
    assert_eq!(
        apply(
            &mut f.app,
            &[colors(
                CaptionId(u64::MAX),
                [1, 2, 3, 4],
                CaptionBackground::None
            )],
            "Missing cue"
        )
        .err()
        .unwrap()
        .code,
        Code::NotFound
    );
    assert_eq!(snapshot(&f.app), before);
    let failed = apply(
        &mut f.app,
        &[
            colors(f.caption, [7, 11, 13, 17], CaptionBackground::None),
            colors(CaptionId(u64::MAX), [1, 2, 3, 4], CaptionBackground::None),
        ],
        "Atomic colors",
    )
    .err()
    .unwrap();
    assert_eq!((failed.code, failed.operation), (Code::NotFound, Some(1)));
    assert_eq!(snapshot(&f.app), before);
    let foreground = [7, 11, 13, 17];
    let changed = apply(
        &mut f.app,
        &[colors(f.caption, foreground, CaptionBackground::None)],
        "Explicit foreground and no background",
    )
    .unwrap();
    assert!(changed.changed);
    assert_eq!(
        changed.operations,
        vec![EditResult::SetCaptionColors {
            caption: U64(f.caption.0)
        }]
    );
    let mut expected = before.project.clone();
    let style = &mut expected.timeline.captions.cue_mut(f.caption).unwrap().style;
    style.text.color = foreground;
    style.background = None;
    assert_eq!(
        f.app.root_project(),
        &expected,
        "every other style field/curve/cue/clip/import byte stays authoritative"
    );
    let after = snapshot(&f.app);
    assert!(
        !apply(
            &mut f.app,
            &[colors(f.caption, foreground, CaptionBackground::None)],
            "Equal absent background"
        )
        .unwrap()
        .changed
    );
    assert_eq!(snapshot(&f.app), after);
    let rgba = [17, 19, 23, 0];
    assert!(
        apply(
            &mut f.app,
            &[colors(f.caption, foreground, CaptionBackground::Rgba(rgba))],
            "Present transparent background"
        )
        .unwrap()
        .changed
    );
    let mut present = expected.clone();
    present
        .timeline
        .captions
        .cue_mut(f.caption)
        .unwrap()
        .style
        .background = Some(rgba);
    assert_eq!(f.app.root_project(), &present);
    assert!(f.app.doc.editor.undo());
    assert_eq!(f.app.root_project(), &expected);
    assert!(f.app.doc.editor.undo());
    assert_eq!(f.app.root_project(), &before.project);
    assert!(!f.app.doc.editor.can_undo());
    assert!(f.app.doc.editor.redo());
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(f.app.state.selection, before.selected);
    assert_eq!(f.app.state.timeline.captions.selected, before.cue);
    assert_eq!(
        (f.app.state.playhead, f.app.state.timeline.range),
        (before.playhead, before.range)
    );
    assert!(
        Capabilities::default()
            .batch_edits
            .iter()
            .any(|op| op == "set_caption_colors")
    );
    f.source_unchanged();
}
