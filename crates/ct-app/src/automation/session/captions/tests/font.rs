//! Bounded saved-name observation, independent of font availability or validation.
use super::*;

#[test]
fn caption_font_wire_requires_both_fields_and_keeps_old_reply_and_typography_exact() {
    for name in [
        "",
        "default",
        " SansSerif ",
        "\0\t\u{7f}file:///not-a-resource",
    ] {
        let wire = json!({"name":name,"name_truncated":false});
        let typed: CaptionFontInfo = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(typed).unwrap(), wire);
    }
    for invalid in [
        json!({"name":"default"}),
        json!({"name_truncated":false}),
        json!({"name":null,"name_truncated":false}),
        json!({"name":"default","name_truncated":"false"}),
        json!({"name":"default","name_truncated":false,"available":true}),
    ] {
        assert!(serde_json::from_value::<CaptionFontInfo>(invalid).is_err());
    }
    assert!(
        serde_json::from_str::<CaptionFontInfo>(
            r#"{"name":"default","name":"other","name_truncated":false}"#
        )
        .is_err()
    );
    let old = json!({"id":"7","start":"0","end":"705600","text":"Old reply","text_truncated":false,"has_fade":false,"has_typewriter":false,"typography":{"size":"48","margin":"-0"}});
    let unavailable: CaptionInfo = serde_json::from_value(old.clone()).unwrap();
    assert_eq!(unavailable.font, None);
    assert_eq!(serde_json::to_value(unavailable).unwrap(), old);
    assert!(
        serde_json::from_value::<CaptionTypography>(
            json!({"size":"48","margin":"0","font":{"name":"default","name_truncated":false}})
        )
        .is_err(),
        "the existing strict typography object has not gained a field"
    );
}

#[test]
fn caption_font_requested_pages_keep_raw_names_utf8_limits_and_retry_without_writes() {
    let (ctx, mut app, _) = fixture();
    // Raw saved setup is an observation fixture, not setter admission evidence.
    app.doc.editor.apply_untracked(|project| {
        let cues = &mut project.timeline.captions.cues;
        cues[0].style.text.font = format!("{}界", "x".repeat(1023));
        cues[1].style.text.font.clear();
        cues[2].style.text.font = " SansSerif \t\u{7f}file:///not-a-resource ".into();
        cues[3].style.text.font = "🙂".repeat(256);
        cues[4].style.text.font = "🙂".repeat(257);
    });
    let before = snapshot(&app);
    let mut session = Session::new(&app, "caption-font-page-token".into()).unwrap();
    let doc = reference(&mut session, &mut app, &ctx, 1);
    let req = request(
        2,
        Some(doc.clone()),
        Command::InspectCaptions {
            offset: U64(0),
            limit: 1,
        },
    );
    let reply = session.dispatch(&mut app, &ctx, req.clone());
    let first = page(reply.clone());
    assert_eq!(first.count, U64(70));
    assert_eq!(first.next_offset, Some(U64(1)));
    assert_eq!(
        first.captions[0].font.as_ref().unwrap(),
        &CaptionFontInfo {
            name: "x".repeat(1023),
            name_truncated: true,
        }
    );
    let tail = page(session.dispatch(
        &mut app,
        &ctx,
        request(
            3,
            Some(doc),
            Command::InspectCaptions {
                offset: U64(1),
                limit: 64,
            },
        ),
    ));
    assert_eq!(tail.captions.len(), 64);
    assert_eq!(tail.next_offset, Some(U64(65)));
    assert!(tail.captions.iter().all(|cue| cue.font.is_some()));
    assert_eq!(tail.captions[0].font.as_ref().unwrap().name, "");
    assert!(!tail.captions[0].font.as_ref().unwrap().name_truncated);
    assert_eq!(
        tail.captions[1].font.as_ref().unwrap().name,
        " SansSerif \t\u{7f}file:///not-a-resource "
    );
    for index in [2, 3] {
        assert_eq!(
            tail.captions[index].font.as_ref().unwrap().name,
            "🙂".repeat(256)
        );
        assert_eq!(
            tail.captions[index].font.as_ref().unwrap().name_truncated,
            index == 3
        );
    }
    assert!(encode_reply(&reply).unwrap().len() <= MAX_REPLY_BYTES);
    assert_eq!(session.dispatch(&mut app, &ctx, req), reply);
    assert_eq!(snapshot(&app), before);
}
