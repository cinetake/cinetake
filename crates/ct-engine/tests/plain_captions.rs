//! Literal clocks and display text; no media, renderer, device or browser.
use ct_engine::captions::{PlainCue, plain_cues, subtitle_track};
use ct_media::SubtitleCodec;
use ct_model::{Project, Time};

#[path = "plain_captions/fixture.rs"]
mod fixture;
use fixture::ms;

#[test]
fn nested_clocks_overlap_freeze_hidden_tracks_and_boundaries_are_literal() {
    let project = fixture::project();
    let before = serde_json::to_vec(&project).unwrap();
    let expected: Vec<_> = [
        (0, 500, "left"),
        (1250, 1500, "root overlap"),
        (1250, 1750, "A & Б"),
        (1250, 1750, "same local id in sibling"),
        (2000, 2500, "frozen"),
        (2500, 3000, "right"),
    ]
    .into_iter()
    .map(|(start, end, text)| PlainCue {
        start: ms(start),
        end: ms(end),
        text: text.into(),
    })
    .collect();
    assert_eq!(plain_cues(&project, (ms(1000), ms(4000))), expected);
    assert_eq!(serde_json::to_vec(&project).unwrap(), before);
}

#[test]
fn plain_text_is_interpreted_once_and_keeps_submillisecond_model_times() {
    let mut project = Project::default();
    let id = project.timeline.captions.add(ms(1500), ms(1501),
        "<v Speaker><b>Grüße</b> &amp; &#x41; Б\n&lt;b&gt;literal&lt;/b&gt; <unknown> &bogus; </script></template>".into());
    let cue = project.timeline.captions.cue_mut(id).unwrap();
    cue.start = ms(1500) + Time(1);
    cue.end = ms(1500) + Time(2);
    project.timeline.captions.validate().unwrap();
    assert_eq!(
        plain_cues(&project, (ms(1000), ms(2000))),
        vec![PlainCue {
            start: ms(500) + Time(1),
            end: ms(500) + Time(2),
            text: "Grüße & A Б\n<b>literal</b> <unknown> &bogus; </script></template>".into(),
        }]
    );
}

#[test]
fn invalid_empty_and_touching_ranges_remain_empty() {
    let mut project = Project::default();
    project
        .timeline
        .captions
        .add(ms(1000), ms(2000), "cue".into());
    for range in [
        (ms(-1), ms(2000)),
        (ms(1000), ms(1000)),
        (ms(2000), ms(1000)),
        (Time::ZERO, ms(1000)),
        (ms(2000), ms(3000)),
    ] {
        assert!(plain_cues(&project, range).is_empty(), "range {range:?}");
    }
}

#[test]
fn clipping_preserves_original_root_order_when_starts_collapse() {
    let mut project = Project::default();
    project
        .timeline
        .captions
        .add(Time::ZERO, ms(6000), "A earlier and longer".into());
    project
        .timeline
        .captions
        .add(ms(1000), ms(5000), "B later and shorter".into());
    // Stored order is intentionally different; validation accepts imported/model
    // data that needs the resolver's canonical stable root-time ordering.
    project.timeline.captions.cues.reverse();
    project.timeline.captions.validate().unwrap();
    let expected = vec![
        PlainCue {
            start: Time::ZERO,
            end: ms(4000),
            text: "A earlier and longer".into(),
        },
        PlainCue {
            start: Time::ZERO,
            end: ms(3000),
            text: "B later and shorter".into(),
        },
    ];
    assert_eq!(plain_cues(&project, (ms(2000), ms(10_000))), expected);
    let native = subtitle_track(&project, (ms(2000), ms(10_000)), SubtitleCodec::MovText);
    assert_eq!(
        native
            .cues
            .iter()
            .map(|cue| cue.text.as_str())
            .collect::<Vec<_>>(),
        ["A earlier and longer", "B later and shorter"]
    );
}

#[test]
fn existing_native_srt_mov_text_and_ass_keep_their_text_policy() {
    let mut project = Project::default();
    project
        .timeline
        .captions
        .add(ms(500), ms(2500), "<b><i>Grüße &amp; Б</i></b>".into());
    for codec in [
        SubtitleCodec::Srt,
        SubtitleCodec::MovText,
        SubtitleCodec::Ass,
    ] {
        let track = subtitle_track(&project, (ms(1000), ms(2000)), codec);
        assert_eq!(track.cues.len(), 1);
        assert_eq!(
            (track.cues[0].start, track.cues[0].end),
            (Time::ZERO, ms(1000))
        );
        match codec {
            // SubRip keeps b/i styling; WebVTT entities are decoded for it.
            SubtitleCodec::Srt => assert_eq!(track.cues[0].text, "<b><i>Grüße & Б</i></b>"),
            SubtitleCodec::MovText => assert_eq!(track.cues[0].text, "Grüße & Б"),
            SubtitleCodec::Ass => {
                assert!(track.header.as_ref().unwrap().contains("[Script Info]"));
                assert!(track.cues[0].text.contains("\\b1\\i1"));
                assert!(track.cues[0].text.ends_with("Grüße & Б"));
            }
        }
    }
}
