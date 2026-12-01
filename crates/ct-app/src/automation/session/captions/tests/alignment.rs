//! Exact stored alignment only; missing old summaries never synthesize defaults.
use super::*;
use ct_model::annotation::HAlign;

#[test]
fn alignment_enum_and_bounded_caption_pages_preserve_stored_values_and_old_unavailable() {
    for (wire, model, typed) in [
        ("left", HAlign::Left, CaptionAlignment::Left),
        ("center", HAlign::Center, CaptionAlignment::Center),
        ("right", HAlign::Right, CaptionAlignment::Right),
    ] {
        let value: CaptionAlignment = serde_json::from_value(json!(wire)).unwrap();
        assert_eq!(value, typed);
        assert_eq!(HAlign::from(value), model);
        assert_eq!(CaptionAlignment::from(model), typed);
        assert_eq!(serde_json::to_value(value).unwrap(), json!(wire));
        let valid = json!({"edit":"set_caption_alignment","caption":"18446744073709551615","alignment":wire});
        assert_eq!(
            serde_json::to_value(serde_json::from_value::<Edit>(valid.clone()).unwrap()).unwrap(),
            valid
        );
    }
    for invalid in [
        json!("Left"),
        json!("CENTER"),
        json!("start"),
        json!("end"),
        json!(""),
        json!(null),
        json!(0),
        json!(["left"]),
        json!({"left":true}),
    ] {
        assert!(serde_json::from_value::<CaptionAlignment>(invalid.clone()).is_err());
        assert!(
            serde_json::from_value::<Edit>(
                json!({"edit":"set_caption_alignment","caption":"1","alignment":invalid})
            )
            .is_err()
        );
    }
    for invalid in [
        json!({"edit":"set_caption_alignment","caption":"1"}),
        json!({"edit":"set_caption_alignment","caption":1,"alignment":"left"}),
        json!({"edit":"set_caption_alignment","caption":"01","alignment":"left"}),
        json!({"edit":"set_caption_alignment","caption":"1","alignment":"left","valign":"top"}),
    ] {
        assert!(serde_json::from_value::<Edit>(invalid).is_err());
    }
    let (ctx, mut app, _) = fixture();
    app.doc.editor.apply_untracked(|project| {
        for (index, cue) in project.timeline.captions.cues.iter_mut().enumerate() {
            cue.style.text.align = match index % 3 {
                0 => HAlign::Left,
                1 => HAlign::Center,
                _ => HAlign::Right,
            };
        }
    });
    let before = snapshot(&app);
    let mut session = Session::new(&app, "alignment-pages-token".into()).unwrap();
    let document = reference(&mut session, &mut app, &ctx, 1);
    let request = request(
        2,
        Some(document),
        Command::InspectCaptions {
            offset: U64(3),
            limit: 64,
        },
    );
    let reply = session.dispatch(&mut app, &ctx, request.clone());
    let page = page(reply.clone());
    assert_eq!(page.count, U64(70));
    assert_eq!(page.captions.len(), 64);
    assert_eq!(page.next_offset, Some(U64(67)));
    for (row, stored) in page
        .captions
        .iter()
        .zip(&before.project.timeline.captions.cues[3..67])
    {
        assert_eq!(row.alignment, Some(stored.style.text.align.into()));
        assert!(row.text.len() <= MAX_INSPECT_TEXT_BYTES);
    }
    assert!(encode_reply(&reply).unwrap().len() <= MAX_REPLY_BYTES);
    assert_eq!(
        session.dispatch(&mut app, &ctx, request),
        reply,
        "exact retry retains requested summaries"
    );
    assert_eq!(snapshot(&app), before);
    let old = json!({"id":"7","start":"0","end":"705600","text":"Old reply","text_truncated":false,"has_fade":false,"has_typewriter":false});
    let unavailable: CaptionInfo = serde_json::from_value(old.clone()).unwrap();
    assert_eq!(unavailable.alignment, None);
    assert_eq!(
        serde_json::to_value(unavailable).unwrap(),
        old,
        "no guessed center in older reply"
    );
}
