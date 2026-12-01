//! Required nullable scalar observations preserve old replies and raw f32 values.
use super::*;

#[test]
fn typography_wire_requires_both_keys_and_observes_finite_or_nonfinite_without_defaults() {
    for wire in [
        json!({"size":"400.125","margin":"-0"}),
        json!({"size":null,"margin":null}),
    ] {
        let typed: CaptionTypography = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(typed).unwrap(), wire);
    }
    for invalid in [
        json!({"size":null}),
        json!({"margin":null}),
        json!({"size":48,"margin":"0"}),
        json!({"size":"48.0","margin":"0"}),
        json!({"size":"NaN","margin":"0"}),
        json!({"size":"48","margin":"0","font":"unrequested"}),
        json!(["48", "0"]),
        json!(null),
    ] {
        assert!(serde_json::from_value::<CaptionTypography>(invalid).is_err());
    }
    assert!(
        serde_json::from_str::<CaptionTypography>(r#"{"size":null,"size":"48","margin":null}"#)
            .is_err()
    );
    let old = json!({"id":"7","start":"0","end":"705600","text":"Old reply","text_truncated":false,"has_fade":false,"has_typewriter":false});
    let unavailable: CaptionInfo = serde_json::from_value(old.clone()).unwrap();
    assert_eq!(unavailable.typography, None);
    assert_eq!(serde_json::to_value(unavailable).unwrap(), old);
    let mut lane = ct_model::captions::CaptionTrack::default();
    let id = lane.add(
        Time::ZERO,
        Time::from_millis(1000),
        "Raw observation".into(),
    );
    let cue = lane.cue_mut(id).unwrap();
    cue.style.text.size = f32::MAX;
    cue.style.margin = -0.0;
    let observed = typography::observe(cue);
    assert_eq!(
        observed.size.as_ref().unwrap().as_str(),
        f32::MAX.to_string()
    );
    assert_eq!(observed.margin.as_ref().unwrap().as_str(), "-0");
    assert_eq!(cue.style.margin.to_bits(), (-0.0_f32).to_bits());
    cue.style.text.size = f32::NAN;
    cue.style.margin = f32::NEG_INFINITY;
    assert_eq!(
        serde_json::to_value(typography::observe(cue)).unwrap(),
        json!({"size":null,"margin":null})
    );
    assert!(cue.style.text.size.is_nan() && cue.style.margin.is_infinite());
}

#[test]
fn caption_typography_requested_pages_and_retry_preserve_model_history_and_raw_bits() {
    let (ctx, mut app, _) = fixture();
    // Raw saved observation setup; not a claim that these values pass the setter.
    app.doc.editor.apply_untracked(|project| {
        let cues = &mut project.timeline.captions.cues;
        cues[0].style.text.size = 400.125;
        cues[0].style.margin = 1000.25;
        cues[1].style.text.size = 0.25;
        cues[1].style.margin = -0.0;
    });
    let before = snapshot(&app);
    let zero_bits = app.root_project().timeline.captions.cues[1]
        .style
        .margin
        .to_bits();
    let mut session = Session::new(&app, "caption-typography-page-token".into()).unwrap();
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
    let observed = first.captions[0].typography.as_ref().unwrap();
    assert_eq!(observed.size.as_ref().unwrap().as_str(), "400.125");
    assert_eq!(observed.margin.as_ref().unwrap().as_str(), "1000.25");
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
    assert!(tail.captions.iter().all(|cue| cue.typography.is_some()));
    let observed = tail.captions[0].typography.as_ref().unwrap();
    assert_eq!(observed.size.as_ref().unwrap().as_str(), "0.25");
    assert_eq!(observed.margin.as_ref().unwrap().as_str(), "-0");
    assert!(encode_reply(&reply).unwrap().len() <= MAX_REPLY_BYTES);
    assert_eq!(
        session.dispatch(&mut app, &ctx, req),
        reply,
        "exact retry preserves the observed page"
    );
    assert_eq!(snapshot(&app), before);
    assert_eq!(
        app.root_project().timeline.captions.cues[1]
            .style
            .margin
            .to_bits(),
        zero_bits
    );
}
