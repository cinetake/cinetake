//! Bounded summaries read the accepted lane without inventing effect durations.
use super::*;

#[test]
fn effect_pages_distinguish_none_canonical_zero_custom_and_unavailable_old_fields_without_edits() {
    let (ctx, mut app, _) = fixture();
    let entry = Time::from_millis(100) + Time(7);
    let exit = Time::from_millis(50) + Time(11);
    let reveal = Time::from_millis(200) + Time(13);
    app.doc.editor.apply_untracked(|project| {
        for cue in &mut project.timeline.captions.cues[..6] {
            cue.fade = None;
            cue.typewriter = None;
        }
        let cue = &mut project.timeline.captions.cues[1];
        let span = cue.end - cue.start;
        cue.fade = Some(CaptionFade::with_durations(span, entry, exit).unwrap());
        cue.typewriter = Some(CaptionTypewriter::with_reveal_duration(span, reveal).unwrap());
        let cue = &mut project.timeline.captions.cues[2];
        let span = cue.end - cue.start;
        cue.fade = Some(CaptionFade::with_durations(span, Time::ZERO, Time::ZERO).unwrap());
        cue.typewriter = Some(CaptionTypewriter::with_reveal_duration(span, Time::ZERO).unwrap());
        for index in [3, 4, 5] {
            let cue = &mut project.timeline.captions.cues[index];
            let span = cue.end - cue.start;
            cue.fade = Some(CaptionFade::preset(span));
            cue.typewriter = Some(CaptionTypewriter::preset(span));
            match index {
                3 => {
                    cue.fade.as_mut().unwrap().shift(Time::from_millis(-10));
                    cue.typewriter
                        .as_mut()
                        .unwrap()
                        .reveal
                        .shift(Time::from_millis(-10));
                }
                4 => {
                    cue.fade.as_mut().unwrap().opacity.value = 0.5;
                    cue.typewriter.as_mut().unwrap().reveal.opacity.value = 0.5;
                }
                _ => {
                    cue.fade
                        .as_mut()
                        .unwrap()
                        .opacity
                        .set_at(Time::from_millis(100), 0.5, true);
                    cue.typewriter.as_mut().unwrap().reveal.opacity.set_at(
                        Time::from_millis(100),
                        0.5,
                        true,
                    );
                    for key in &mut cue.fade.as_mut().unwrap().opacity.keyframes {
                        key.easing = ct_model::Easing::Linear;
                    }
                    for key in &mut cue.typewriter.as_mut().unwrap().reveal.opacity.keyframes {
                        key.easing = ct_model::Easing::Linear;
                    }
                }
            }
        }
        // A full requested page also exercises JSON's six-byte control escaping.
        for cue in &mut project.timeline.captions.cues[4..] {
            cue.text = "\u{1}".repeat(MAX_INSPECT_TEXT_BYTES);
        }
    });
    app.root_project().timeline.validate().unwrap();
    let before = snapshot(&app);
    let mut session = Session::new(&app, "caption-effect-summary-token".into()).unwrap();
    let doc = reference(&mut session, &mut app, &ctx, 1);
    let req = request(
        2,
        Some(doc.clone()),
        Command::InspectCaptions {
            offset: U64(0),
            limit: 4,
        },
    );
    let reply = session.dispatch(&mut app, &ctx, req.clone());
    let first = page(reply.clone());
    assert_eq!(first.count, U64(70));
    assert_eq!(first.next_offset, Some(U64(4)));
    assert_eq!(first.captions.len(), 4);
    assert_eq!(
        (first.captions[0].fade, first.captions[0].typewriter),
        (
            Some(CaptionFadeInfo::None),
            Some(CaptionTypewriterInfo::None)
        )
    );
    assert!(!first.captions[0].has_fade && !first.captions[0].has_typewriter);
    assert!(first.captions[0].text_truncated);
    assert_eq!(first.captions[0].text.len(), 1023);
    assert_eq!(
        first.captions[1].fade,
        Some(CaptionFadeInfo::Canonical {
            entry: I64(entry.ticks()),
            exit: I64(exit.ticks())
        })
    );
    assert_eq!(
        first.captions[1].typewriter,
        Some(CaptionTypewriterInfo::Canonical {
            duration: I64(reveal.ticks())
        })
    );
    assert_eq!(
        first.captions[2].fade,
        Some(CaptionFadeInfo::Canonical {
            entry: I64(0),
            exit: I64(0)
        })
    );
    assert_eq!(
        first.captions[2].typewriter,
        Some(CaptionTypewriterInfo::Canonical { duration: I64(0) })
    );
    assert!(first.captions[2].has_fade && first.captions[2].has_typewriter);
    assert_eq!(
        (first.captions[3].fade, first.captions[3].typewriter),
        (
            Some(CaptionFadeInfo::Custom),
            Some(CaptionTypewriterInfo::Custom)
        )
    );
    assert_eq!(
        serde_json::to_value(first.captions[3].fade).unwrap(),
        json!({"state":"custom"})
    );
    assert_eq!(
        serde_json::to_value(first.captions[1].fade).unwrap(),
        json!({"state":"canonical","entry":entry.ticks().to_string(),"exit":exit.ticks().to_string()})
    );
    assert_eq!(
        serde_json::to_value(first.captions[2].typewriter).unwrap(),
        json!({"state":"canonical","duration":"0"})
    );
    assert_eq!(
        session.dispatch(&mut app, &ctx, req),
        reply,
        "retry is the same bounded accepted page"
    );
    let rest_reply = session.dispatch(
        &mut app,
        &ctx,
        request(
            3,
            Some(doc.clone()),
            Command::InspectCaptions {
                offset: U64(4),
                limit: 64,
            },
        ),
    );
    assert!(encode_reply(&rest_reply).unwrap().len() <= MAX_REPLY_BYTES);
    let rest = page(rest_reply);
    assert_eq!(rest.captions.len(), 64);
    assert_eq!(rest.next_offset, Some(U64(68)));
    for cue in &rest.captions[..2] {
        assert_eq!(
            (cue.fade, cue.typewriter),
            (
                Some(CaptionFadeInfo::Custom),
                Some(CaptionTypewriterInfo::Custom)
            )
        );
    }
    assert!(rest.captions.iter().all(|cue| cue.fade.is_some()
        && cue.typewriter.is_some()
        && cue.text.len() <= MAX_INSPECT_TEXT_BYTES));
    let tail = page(session.dispatch(
        &mut app,
        &ctx,
        request(
            4,
            Some(doc),
            Command::InspectCaptions {
                offset: U64(68),
                limit: 64,
            },
        ),
    ));
    assert_eq!(tail.captions.len(), 2);
    assert_eq!(tail.next_offset, None);
    assert_eq!(snapshot(&app), before);
    let wire = serde_json::to_string(&first).unwrap();
    assert!(!wire.contains("opacity") && !wire.contains("keyframes"));
    let old = json!({"id":"7","start":"0","end":"705600","text":"Old reply","text_truncated":false,"has_fade":true,"has_typewriter":true});
    let unavailable: CaptionInfo = serde_json::from_value(old.clone()).unwrap();
    assert_eq!((unavailable.fade, unavailable.typewriter), (None, None));
    assert_eq!(
        serde_json::to_value(unavailable).unwrap(),
        old,
        "old missing fields remain unavailable, not inferred none"
    );
    let mut invalid = app.project().timeline.captions.cues[2].clone();
    for (start, end) in [(0, 0), (10, 5), (i64::MIN, i64::MAX)] {
        invalid.start = Time(start);
        invalid.end = Time(end);
        assert_eq!(
            super::super::effects(&invalid),
            (CaptionFadeInfo::Custom, CaptionTypewriterInfo::Custom),
            "present effects require a checked positive span"
        );
    }
    assert_eq!(snapshot(&app), before);
}
