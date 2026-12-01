//! Current accepted style bytes, including explicit absent and transparent fills.
use super::*;

#[test]
fn color_pages_preserve_null_alpha_zero_opaque_bytes_and_old_unavailable_fields_without_edits() {
    let (ctx, mut app, _) = fixture();
    app.doc.editor.apply_untracked(|project| {
        for (index, cue) in project.timeline.captions.cues.iter_mut().enumerate() {
            let byte = u8::try_from(index).unwrap();
            cue.style.text.color = [byte, 255 - byte, 17, if index % 2 == 0 { 0 } else { 255 }];
            cue.style.background = match index % 3 {
                0 => None,
                1 => Some([17, 19, 23, 0]),
                _ => Some([255, 128, 0, 255]),
            };
        }
    });
    let before = snapshot(&app);
    let mut session = Session::new(&app, "caption-colors-inspect-token".into()).unwrap();
    let doc = reference(&mut session, &mut app, &ctx, 1);
    let req = request(
        2,
        Some(doc.clone()),
        Command::InspectCaptions {
            offset: U64(0),
            limit: 3,
        },
    );
    let reply = session.dispatch(&mut app, &ctx, req.clone());
    let first = page(reply.clone());
    assert_eq!(first.count, U64(70));
    assert_eq!(first.next_offset, Some(U64(3)));
    assert_eq!(first.captions.len(), 3);
    assert_eq!(
        first.captions[0].colors,
        Some(CaptionColorsInfo {
            foreground: [0, 255, 17, 0],
            background: CaptionBackground::None
        })
    );
    assert_eq!(
        first.captions[1].colors,
        Some(CaptionColorsInfo {
            foreground: [1, 254, 17, 255],
            background: CaptionBackground::Rgba([17, 19, 23, 0])
        })
    );
    assert_eq!(
        first.captions[2].colors,
        Some(CaptionColorsInfo {
            foreground: [2, 253, 17, 0],
            background: CaptionBackground::Rgba([255, 128, 0, 255])
        })
    );
    assert!(
        first.captions[0].has_fade
            && first.captions[0].has_typewriter
            && first.captions[0].fade.is_some()
            && first.captions[0].typewriter.is_some()
    );
    assert_eq!(first.captions[0].text.len(), 1023);
    assert!(first.captions[0].text_truncated);
    assert_eq!(
        serde_json::to_value(first.captions[0].colors).unwrap(),
        json!({"foreground":[0,255,17,0],"background":null})
    );
    assert_eq!(
        serde_json::to_value(first.captions[1].colors).unwrap(),
        json!({"foreground":[1,254,17,255],"background":[17,19,23,0]})
    );
    assert_eq!(
        session.dispatch(&mut app, &ctx, req),
        reply,
        "exact retry retains its bounded original colors"
    );
    let middle_reply = session.dispatch(
        &mut app,
        &ctx,
        request(
            3,
            Some(doc.clone()),
            Command::InspectCaptions {
                offset: U64(3),
                limit: 64,
            },
        ),
    );
    assert!(encode_reply(&middle_reply).unwrap().len() <= MAX_REPLY_BYTES);
    let middle = page(middle_reply);
    assert_eq!(middle.captions.len(), 64);
    assert_eq!(middle.next_offset, Some(U64(67)));
    for (row, stored) in middle
        .captions
        .iter()
        .zip(&before.project.timeline.captions.cues[3..67])
    {
        let actual = row
            .colors
            .expect("new replies always expose actual accepted colors");
        assert_eq!(actual.foreground, stored.style.text.color);
        assert_eq!(
            actual.background,
            stored
                .style
                .background
                .map_or(CaptionBackground::None, CaptionBackground::Rgba)
        );
        assert!(row.text.len() <= MAX_INSPECT_TEXT_BYTES);
    }
    let tail = page(session.dispatch(
        &mut app,
        &ctx,
        request(
            4,
            Some(doc),
            Command::InspectCaptions {
                offset: U64(67),
                limit: 64,
            },
        ),
    ));
    assert_eq!(tail.captions.len(), 3);
    assert_eq!(tail.next_offset, None);
    assert!(tail.captions.iter().all(|cue| cue.colors.is_some()));
    assert_eq!(snapshot(&app), before);
    let old = json!({"id":"7","start":"0","end":"705600","text":"Old reply","text_truncated":false,"has_fade":true,"has_typewriter":true,"fade":{"state":"custom"},"typewriter":{"state":"custom"}});
    let unavailable: CaptionInfo = serde_json::from_value(old.clone()).unwrap();
    assert_eq!(unavailable.colors, None);
    assert_eq!(
        serde_json::to_value(unavailable).unwrap(),
        old,
        "missing old colors must not become guessed model defaults"
    );
    for invalid in [
        json!({"foreground":[1,2,3,4]}),
        json!({"background":null}),
        json!({"foreground":[1,2,3],"background":null}),
        json!({"foreground":[1,2,3,256],"background":null}),
        json!({"foreground":[1,2,3,4],"background":[0,0,0]}),
        json!({"foreground":[1,2,3,4],"background":[0,0,0,-1]}),
        json!({"foreground":[1,2,3,4],"background":[0,0,0,0.0]}),
        json!({"foreground":[1,2,3,4],"background":null,"font":"not exposed"}),
    ] {
        assert!(serde_json::from_value::<CaptionColorsInfo>(invalid).is_err());
    }
    assert_eq!(snapshot(&app), before);
}
