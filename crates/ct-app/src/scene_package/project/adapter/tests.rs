use super::super::{
    Manifest, fixtures,
    import::{Cut, CutKind, Plan, plan},
    manifest::without_profile,
    validate,
};
use super::{NoteKind, Source, check, project};
use crate::scene_package::reader::report::Severity;
use ct_model::{
    Easing, MediaInfo, Project, Time,
    annotation::VAlign,
    timeline::{ClipSource, Track},
    transition::TransitionKind,
};
use std::path::PathBuf;

const FLICKS: i64 = 705_600_000;

fn example() -> (Manifest, Plan) {
    let manifest = validate(&fixtures::bytes(
        "examples/manifests/valid/project-cut.json",
    ))
    .unwrap();
    let plan = plan(&manifest);
    (manifest, plan)
}

/// Copies as long as the manifest declares their media, described as the editor
/// describes an editing copy: one picture stream, or one sound stream.
pub(in crate::scene_package::project) fn sources(manifest: &Manifest) -> Vec<Source> {
    use super::super::Format;
    use ct_model::{AudioStreamInfo, VideoStreamInfo};
    let source = |medium: &super::super::Medium| {
        let (video, audio) = match &medium.format {
            Format::Video {
                width,
                height,
                frame_rate,
                ..
            } => (
                vec![VideoStreamInfo {
                    index: 0,
                    width: *width,
                    height: *height,
                    frame_rate: Some(*frame_rate),
                    codec: "ffv1".into(),
                    pixel_format: "yuv420p".into(),
                    rotation: 0,
                    bit_rate: None,
                    title: None,
                }],
                Vec::new(),
            ),
            Format::Audio(sound) => (
                Vec::new(),
                vec![AudioStreamInfo {
                    index: 0,
                    sample_rate: sound.sample_rate,
                    channels: u16::from(sound.channels),
                    codec: "pcm_f32le".into(),
                    bit_rate: None,
                    title: None,
                }],
            ),
        };
        Source {
            media_id: medium.id.clone(),
            name: medium.name.clone().unwrap_or_else(|| medium.id.clone()),
            path: PathBuf::from("media").join(&medium.id),
            info: MediaInfo {
                duration: Time::ZERO,
                container: "matroska,webm".into(),
                video,
                audio,
                file_size: 0,
                is_still_image: false,
            },
            duration: medium.duration,
        }
    };
    manifest.media.iter().map(source).collect()
}

/// The sound track of the plan at `number`, as the project stores it.
fn sound(tracks: &[Track], number: usize) -> &Track {
    &tracks[tracks.len() - 2 - number]
}

fn refusal(report: &super::Report) -> &str {
    assert!(report.valid && !report.accepted, "{report:#?}");
    assert_eq!(report.issues[0].code, "PRF-002");
    &report.issues[0].message
}

/// Every field of the plan, in the project the adapter built or the editor read
/// back from a project file.
pub(in crate::scene_package::project) fn holds(built: &Project, plan: &Plan, manifest: &Manifest) {
    // The canvas, with a black background.
    assert_eq!(
        built.settings.canvas,
        [plan.canvas.width, plan.canvas.height]
    );
    assert_eq!(built.settings.frame_rate, plan.canvas.frame_rate);
    assert_eq!(
        (built.settings.sample_rate, plan.canvas.sample_rate),
        (48_000, 48_000)
    );
    assert_eq!(
        (built.settings.background, plan.canvas.background),
        ([0, 0, 0, 255], "#000000")
    );
    assert!(built.settings.watermark.is_none() && built.theme.is_none());

    // One medium per medium of the plan, in its order, as long as its copy, with
    // the provenance it came with.
    assert_eq!(built.media.len(), plan.media.len());
    for ((stored, planned), declared) in built.media.iter().zip(&plan.media).zip(&manifest.media) {
        assert_eq!(stored.info.duration, declared.duration, "{}", planned.id);
        assert!(stored.cursor.is_none());
    }
    // Every media item carries what the package says about its medium, as the
    // package says it, also where it says that it does not know.
    for (stored, planned) in built.media.iter().zip(&plan.media) {
        assert_eq!(
            stored.provenance.as_ref(),
            Some(&planned.provenance),
            "{}",
            planned.id
        );
    }

    // Track order: the picture track is the top layer, the sound tracks follow
    // below it in the plan's order. Nothing of a track is switched on.
    let tracks = &built.timeline.tracks;
    assert_eq!(tracks.len(), plan.sound.len() + 1);
    for track in tracks {
        assert!(track.ducking.is_none() && !track.magnetic && !track.locked);
    }
    let picture = tracks.last().unwrap();
    assert_eq!(picture.hidden, plan.picture_hidden);
    assert!(!picture.muted && picture.volume == 1.0 && picture.name.is_none());

    // The picture: clip starts, durations and source positions in ticks, silent,
    // at the canvas's own size, with nothing added.
    assert_eq!(picture.clips.len(), plan.picture.len());
    for (clip, planned) in picture.clips.iter().zip(&plan.picture) {
        assert_eq!(
            (
                clip.start.ticks(),
                clip.duration.ticks(),
                clip.source_in.ticks()
            ),
            (
                planned.start.ticks(),
                planned.duration.ticks(),
                planned.source_in.ticks()
            ),
            "{}",
            planned.item_id
        );
        let media = built.media.iter().position(|medium| match clip.source {
            ClipSource::Media {
                media,
                video_stream: Some(0),
                audio_stream: None,
            } => media == medium.id,
            _ => false,
        });
        assert_eq!(plan.media[media.unwrap()].id, planned.media_id);
        let fresh = ct_model::timeline::Clip::new(
            clip.start,
            clip.duration,
            clip.source.clone(),
            clip.source_in,
            clip.source_len,
        );
        assert_eq!(clip.transform, fresh.transform);
        assert_eq!(clip.effects, fresh.effects);
        assert_eq!(clip.cursor, fresh.cursor);
        assert_eq!(clip.audio, fresh.audio);
        assert!(clip.timed_layout.is_none() && clip.link.is_none() && clip.name.is_none());
        assert_eq!(clip.transform.scale.value, 1.0);
        assert_eq!(clip.speed, ct_model::Speed::NORMAL);
    }
    // Cut kinds and halves: a hard cut is no transition, a fade through black is
    // one of twice its half with straight ramps.
    for cut in &plan.cuts {
        let index = picture.clips.iter().position(|clip| clip.end() == cut.at);
        let index = index.expect("a clip that ends at the cut");
        assert_eq!(picture.clips[index + 1].start, cut.at);
        let held = picture.transition_between(index);
        match cut.kind {
            CutKind::Cut => assert_eq!(held, None),
            CutKind::FadeThroughBlack { half } => {
                let held = held.expect("a transition");
                assert_eq!(held.kind, TransitionKind::FadeThroughBlack);
                assert_eq!(held.duration.ticks(), 2 * half.ticks());
                assert!(held.easing.is_none());
            }
        }
    }

    // The sound: track gains through `linear_gain`, mutes, and every clip.
    for (number, planned) in plan.sound.iter().enumerate() {
        let track = sound(tracks, number);
        assert_eq!(track.name.as_deref(), Some(planned.track_id.as_str()));
        assert_eq!(track.volume, super::linear_gain(planned.gain_db) as f32);
        assert_eq!((track.muted, track.hidden), (planned.muted, false));
        assert_eq!(track.clips.len(), planned.clips.len());
        for (clip, item) in track.clips.iter().zip(&planned.clips) {
            assert_eq!(
                (
                    clip.start.ticks(),
                    clip.duration.ticks(),
                    clip.source_in.ticks()
                ),
                (
                    item.start.ticks(),
                    item.duration.ticks(),
                    item.source_in.ticks()
                ),
                "{}",
                item.item_id
            );
            assert!(matches!(
                clip.source,
                ClipSource::Media {
                    video_stream: None,
                    audio_stream: Some(0),
                    ..
                }
            ));
            // The item gain, silence for a muted item, and fades as straight
            // ramps of the amplitude between zero and the gain.
            let gain = super::linear_gain(item.gain_db) as f32;
            let volume = &clip.audio.volume;
            let faded = item.fade_in > Time::ZERO || item.fade_out > Time::ZERO;
            if item.muted {
                assert!(!volume.is_animated() && volume.value == 0.0);
            } else if !faded {
                assert!(!volume.is_animated());
                assert_eq!(volume.value, gain);
            } else {
                assert!(
                    volume
                        .keyframes
                        .iter()
                        .all(|key| key.easing == Easing::Linear)
                );
                let half = |time: Time| Time::from_ticks(time.ticks() / 2);
                let out = Time::from_ticks(item.duration.ticks() - item.fade_out.ticks());
                assert_eq!((volume.at(item.fade_in), volume.at(out)), (gain, gain));
                if item.fade_in > Time::ZERO {
                    assert_eq!(volume.at(Time::ZERO), 0.0);
                    assert!((volume.at(half(item.fade_in)) - gain / 2.0).abs() < 1e-6);
                }
                if item.fade_out > Time::ZERO {
                    assert_eq!(volume.at(item.duration), 0.0);
                    let middle = Time::from_ticks(out.ticks() + item.fade_out.ticks() / 2);
                    assert!((volume.at(middle) - gain / 2.0).abs() < 1e-4);
                }
            }
            assert_eq!(
                (clip.audio.fade_in, clip.audio.fade_out),
                (Time::ZERO, Time::ZERO)
            );
            assert_eq!(clip.audio.effects, ct_model::audio::AudioEffects::default());
            assert_eq!(clip.audio.pitch, 0.0);
        }
    }

    // Captions: times and text of every cue, the core style in canvas pixels.
    let cues = &built.timeline.captions.cues;
    let planned = plan.captions.as_ref().map_or(&[][..], |track| &track.cues);
    assert_eq!(cues.len(), planned.len());
    let pixels = |fraction: f64| (fraction * f64::from(plan.canvas.height)) as f32;
    let colour = |text: &str| {
        let part = |at: usize| u8::from_str_radix(&text[at..at + 2], 16).unwrap();
        [part(1), part(3), part(5), 255]
    };
    for (cue, planned) in cues.iter().zip(planned) {
        assert_eq!(
            (cue.start, cue.end, &cue.text),
            (planned.start, planned.end, &planned.text)
        );
        let style = &plan.captions.as_ref().unwrap().style;
        assert_eq!(cue.style.text.size, pixels(style.size_fraction));
        // The text stands at the bottom of its box, and the box as far above the
        // lower edge as puts the last baseline where the package has it.
        assert_eq!(cue.style.text.valign, VAlign::Bottom);
        let mut text = cue.style.text.clone();
        text.text.clone_from(&cue.text);
        let width = plan.canvas.width as f32 * 0.9;
        let above = ct_draw::last_baseline_above_text_bottom(&text, width).unwrap();
        assert!(above > 0.0 && above < cue.style.text.size);
        let margin = pixels(style.bottom_fraction) - above;
        assert_eq!(cue.style.margin, margin.max(0.0));
        assert_eq!(cue.style.text.color, colour(&style.text_color));
        let outline = cue
            .style
            .text
            .outline
            .map(|outline| (outline.color, outline.width));
        let expected = style
            .outline_color
            .as_deref()
            .zip(style.outline_width)
            .filter(|(_, width)| *width > 0.0)
            .map(|(color, width)| (colour(color), pixels(width)));
        assert_eq!(outline, expected);
        assert!(cue.style.background.is_none() && cue.style.text.padding == 0.0);
        assert!(cue.fade.is_none() && cue.typewriter.is_none() && cue.motion.is_none());
    }
    // Markers: one per chapter.
    let markers: Vec<_> = built
        .timeline
        .markers
        .iter()
        .map(|m| (m.time, m.label.as_str()))
        .collect();
    let planned: Vec<_> = plan
        .markers
        .iter()
        .map(|m| (m.time, m.label.as_str()))
        .collect();
    assert_eq!(markers, planned);
    assert!(built.timeline.camera.is_none());
}

#[test]
fn example_project_holds_the_plan_field_by_field() {
    let (manifest, plan) = example();
    check(&plan).unwrap();
    let imported = project(&plan, &sources(&manifest)).unwrap();
    let built = &imported.project;
    holds(built, &plan, &manifest);
    // The example cuts hard once and fades through black once, a third of a second
    // each way; its effect plays 6 dB lower; its captions are white on a black
    // outline at six hundredths of the canvas height.
    let kinds: Vec<_> = plan.cuts.iter().map(|cut| cut.kind).collect();
    let third = Time::from_ticks(FLICKS / 3);
    assert_eq!(
        kinds,
        [CutKind::Cut, CutKind::FadeThroughBlack { half: third }]
    );
    let effect = &sound(&built.timeline.tracks, 2).clips[0];
    assert!((effect.audio.volume.value - 0.501_187_2).abs() < 1e-6);
    let cue = &built.timeline.captions.cues[0];
    assert_eq!(
        cue.style.text.size,
        (0.06 * f64::from(plan.canvas.height)) as f32
    );
    assert_eq!(cue.style.text.color, [255, 255, 255, 255]);
    assert_eq!(cue.style.text.outline.unwrap().color, [0, 0, 0, 255]);
    for (stored, planned) in built.media.iter().zip(&plan.media) {
        assert_eq!(stored.path, PathBuf::from("media").join(&planned.id));
    }

    // What was written in the editor's terms: the example has captions.
    let notes: Vec<_> = imported.notes.iter().map(|note| note.kind).collect();
    assert_eq!(notes, [NoteKind::CaptionLanguage]);

    // The project is one the editor saves and reads back unchanged.
    let json = built.to_json(None).unwrap();
    let reread = ct_model::Project::from_json(&json, None).unwrap();
    assert_eq!(reread.to_json(None).unwrap(), json);
}

#[test]
fn fade_through_black_is_one_transition_of_twice_the_half() {
    let (manifest, mut plan) = example();
    let half = Time::from_ticks(FLICKS / 5);
    plan.cuts[0].kind = CutKind::FadeThroughBlack { half };
    plan.cuts[1].kind = CutKind::Cut;
    let imported = project(&plan, &sources(&manifest)).unwrap();
    let picture = imported.project.timeline.tracks.last().unwrap();
    let held = picture.transition_between(0).unwrap();
    assert_eq!(held.kind, TransitionKind::FadeThroughBlack);
    assert_eq!(held.duration.ticks(), 2 * half.ticks());
    // No easing: the two ramps are straight, as the package defines them.
    assert!(held.easing.is_none());
    assert_eq!(picture.transition_between(1), None);
    // Its two ramps, a quarter of the way into each half: the outgoing picture is
    // three quarters shown, the incoming one a quarter.
    use ct_model::transition::Role;
    let out = held.effect(Role::Outgoing, 0.125, true);
    let into = held.effect(Role::Incoming, 0.625, true);
    assert_eq!(
        (out.fade, into.fade),
        ([0.0, 0.0, 0.0, 0.25], [0.0, 0.0, 0.0, 0.75])
    );

    // Both fades of the middle clip together, each as long as the clip allows: the
    // package holds them (one second and one second in a clip of two), the editor
    // needs twice their sum inside the clip. That is refused, not shortened.
    let half = Time::from_ticks(FLICKS);
    for cut in &mut plan.cuts {
        cut.kind = CutKind::FadeThroughBlack { half };
    }
    let report = project(&plan, &sources(&manifest)).unwrap_err();
    assert!(
        refusal(&report).contains("cannot hold the fade between"),
        "{report:#?}"
    );
    assert_eq!(check(&plan).unwrap_err(), report);
    // Half of that fits: two fades of half a second in a clip of two seconds.
    let half = Time::from_ticks(FLICKS / 2);
    for cut in &mut plan.cuts {
        cut.kind = CutKind::FadeThroughBlack { half };
    }
    let imported = project(&plan, &sources(&manifest)).unwrap();
    let picture = imported.project.timeline.tracks.last().unwrap();
    for index in 0..2 {
        assert_eq!(
            picture.transition_between(index).unwrap().duration.ticks(),
            FLICKS
        );
    }
}

#[test]
fn sound_fades_are_straight_ramps_and_mutes_are_silence() {
    let (manifest, mut plan) = example();
    {
        let item = &mut plan.sound[0].clips[0];
        item.gain_db = -6.0;
        item.fade_in = Time::from_ticks(FLICKS / 2);
        item.fade_out = Time::from_ticks(FLICKS / 4);
    }
    plan.sound[0].clips[1].muted = true;
    plan.sound[0].clips[1].gain_db = 3.0;
    plan.sound[1].gain_db = -12.0;
    plan.sound[1].muted = true;
    plan.picture_hidden = true;
    let imported = project(&plan, &sources(&manifest)).unwrap();
    let tracks = &imported.project.timeline.tracks;
    assert!(tracks.last().unwrap().hidden);
    let music = sound(tracks, 1);
    assert!(music.muted && (music.volume - 0.251_188_64).abs() < 1e-6);

    // The fades: amplitude from zero to the item gain and back, in straight lines.
    let faded = &sound(tracks, 0).clips[0];
    let gain = super::linear_gain(-6.0) as f32;
    let volume = &faded.audio.volume;
    let keys: Vec<_> = volume
        .keyframes
        .iter()
        .map(|key| (key.time.ticks(), key.value))
        .collect();
    let length = faded.duration.ticks();
    assert_eq!(
        keys,
        [
            (0, 0.0),
            (FLICKS / 2, gain),
            (length - FLICKS / 4, gain),
            (length, 0.0)
        ]
    );
    assert!(
        volume
            .keyframes
            .iter()
            .all(|key| key.easing == Easing::Linear)
    );
    let at = |ticks: i64| volume.at(Time::from_ticks(ticks));
    assert!((at(FLICKS / 4) - gain / 2.0).abs() < 1e-6);
    assert!((at(FLICKS / 8) - gain / 4.0).abs() < 1e-6);
    assert_eq!(at(FLICKS), gain);
    assert!((at(length - FLICKS / 8) - gain / 2.0).abs() < 1e-6);
    // The editor's own clip fades, which follow another curve, stay unused.
    assert_eq!(
        (faded.audio.fade_in, faded.audio.fade_out),
        (Time::ZERO, Time::ZERO)
    );

    // The muted item: a clip at volume zero.
    let muted = &sound(tracks, 0).clips[1];
    assert!(!muted.audio.volume.is_animated() && muted.audio.volume.value == 0.0);
    let notes: Vec<_> = imported
        .notes
        .iter()
        .map(|note| (note.kind, note.objects.join(",")))
        .collect();
    assert_eq!(notes[0], (NoteKind::SoundFades, "n1".to_owned()));
    assert_eq!(notes[1], (NoteKind::MutedItems, "n2".to_owned()));

    // Fades that fill their item meet in one keyframe.
    let item = &mut plan.sound[0].clips[0];
    (item.fade_in, item.fade_out) = (Time::from_ticks(FLICKS), Time::from_ticks(FLICKS));
    let imported = project(&plan, &sources(&manifest)).unwrap();
    let volume = &sound(&imported.project.timeline.tracks, 0).clips[0]
        .audio
        .volume;
    let keys: Vec<_> = volume
        .keyframes
        .iter()
        .map(|key| (key.time.ticks(), key.value))
        .collect();
    assert_eq!(keys, [(0, 0.0), (FLICKS, gain), (2 * FLICKS, 0.0)]);
}

#[test]
fn what_the_model_cannot_hold_is_refused() {
    let (manifest, plan) = example();
    let copies = sources(&manifest);
    let refused = |change: &dyn Fn(&mut Plan, &mut Vec<Source>)| {
        let (mut plan, mut copies) = (plan.clone(), copies.clone());
        change(&mut plan, &mut copies);
        let report = project(&plan, &copies).unwrap_err();
        refusal(&report).to_owned()
    };
    // A copy one frame shorter than the item needs: the medium passed its check
    // inside the tolerance, and the clip cannot be shown to its end.
    let short =
        refused(&|_, copies| copies[0].duration = Time::from_ticks(2 * FLICKS - FLICKS / 30));
    assert!(short.contains("cannot show item s1 exactly"), "{short}");
    // No copy of a medium, and a copy of the wrong kind for its item.
    assert!(
        refused(&|_, copies| drop(copies.remove(3))).contains("no editing copy of medium aud_n1")
    );
    assert!(
        refused(&|plan, _| plan.sound[0].clips[0].media_id = "vid_scene_1".into())
            .contains("no medium vid_scene_1 of the kind")
    );
    // Two items of one track at one time.
    let overlap = refused(&|plan, _| plan.sound[0].clips[1].start = Time::from_ticks(FLICKS));
    assert!(overlap.contains("cannot place item n2"), "{overlap}");
    // An item shorter than the editor's shortest clip.
    let tiny = refused(&|plan, _| plan.sound[2].clips[0].duration = Time::from_ticks(1000));
    assert!(tiny.contains("shortest clip"), "{tiny}");
    // Times are added with checks: a sum outside the editor's range is refused.
    let far = refused(&|plan, copies| {
        plan.sound[2].clips[0].start = Time::from_ticks(i64::MAX - 10);
        copies[6].duration = Time::MAX;
    });
    assert!(far.contains("leaves the editor's range"), "{far}");
    let fade = refused(&|plan, _| {
        plan.cuts[0] = Cut {
            kind: CutKind::FadeThroughBlack {
                half: Time::from_ticks(i64::MAX / 2 + 1),
            },
            ..plan.cuts[0].clone()
        }
    });
    assert!(fade.contains("leaves the editor's range"), "{fade}");
}

/// What the profile refuses for the editor's model since 0.4.10 (fades through
/// black that do not fit doubled, items under 1 ms), and nothing else.
fn refused_for_the_model(report: &super::Report) -> bool {
    let mut refusals = report
        .issues
        .iter()
        .filter(|issue| issue.severity == Severity::Refusal)
        .peekable();
    refusals.peek().is_some()
        && refusals.all(|issue| {
            issue.code == "PRF-002"
                && (issue.message.contains("twice the fades through black")
                    || issue.message.contains("items of at least 1 ms"))
        })
}

/// The adapter's own check is a safety net behind admission and never disagrees
/// with it: both new refused examples of 0.4.10 are refused by the profile at the
/// validator's pointers and, converted without the profile, by the adapter too.
#[test]
fn adapter_check_refuses_what_the_profile_refuses_for_the_model() {
    let cases: [(&str, &[&str], &str); 2] = [
        (
            "fade-fit",
            &["/timeline/tracks/0/items/1", "/timeline/tracks/0/items/2"],
            "cannot hold the fade between s2 and s3 exactly",
        ),
        (
            "short-sound",
            &["/timeline/tracks/3/items/0/duration"],
            "cannot hold item fx1: the editor's shortest clip",
        ),
    ];
    for (name, pointers, said) in cases {
        let bytes = fixtures::bytes(&format!(
            "examples/manifests/valid/project-cut-refused-{name}.json"
        ));
        let report = validate(&bytes).unwrap_err();
        assert!(report.valid && refused_for_the_model(&report), "{name}");
        let at: Vec<_> = report
            .issues
            .iter()
            .filter(|issue| issue.severity == Severity::Refusal)
            .map(|issue| issue.pointer.as_str())
            .collect();
        assert_eq!(at, pointers, "{name}");
        let unasked = without_profile(&bytes).unwrap();
        let own = check(&plan(&unasked)).unwrap_err();
        assert!(refusal(&own).contains(said), "{name}: {own:#?}");
    }
}

/// The same over the recorded corpus: the adapter holds every manifest admission
/// accepts, and refuses every valid one the profile refuses for the model only.
#[test]
fn adapter_check_agrees_with_admission_on_the_corpus() {
    let (corpus, recorded) = fixtures::corpus();
    let (mut held, mut refused) = (Vec::new(), Vec::new());
    for case in &corpus.cases {
        let bytes = corpus.manifest(case);
        match validate(&bytes) {
            Ok(manifest) => {
                let own = check(&plan(&manifest));
                assert!(own.is_ok(), "{}: {own:#?}", case.name);
                held.push(case.name.as_str());
            }
            Err(report) if report.valid && refused_for_the_model(&report) => {
                let unasked = without_profile(&bytes).unwrap();
                let own = check(&plan(&unasked));
                assert!(own.is_err(), "{}: the adapter holds it", case.name);
                refused.push(case.name.as_str());
            }
            Err(_) => {}
        }
    }
    if recorded {
        assert!(held.len() >= 130, "{} admitted cases", held.len());
        for name in [
            "transitions-meet-in-item",
            "fade-whole-items",
            "fade-one-frame-over",
            "fades-both-sides-over",
            "item-under-1-ms",
            "item-one-sample-under-1-ms",
        ] {
            assert!(refused.contains(&name), "{name}: {refused:?}");
        }
        for name in ["fade-fits-exactly", "fades-both-sides-fit", "item-of-1-ms"] {
            assert!(held.contains(&name), "{name}");
        }
    }
}

/// The lower edge of the lowest row of a drawn caption that text covers at least
/// half, in canvas pixels from the top, with the caption drawn as an export draws
/// it. For capitals without descenders this approximates the last baseline.
fn drawn_baseline(project: &Project, time: Time) -> f32 {
    use ct_render::LayerContent;
    let mut cache = ct_engine::annotations::AnnotationCache::new();
    let layers = ct_engine::captions::layers(project, time, 1.0, &mut cache);
    let [layer] = layers.as_slice() else {
        panic!("{} caption layers", layers.len());
    };
    let LayerContent::PremultipliedImage(image) = &layer.content else {
        panic!("a caption is a drawn image");
    };
    let (width, height) = (image.width as usize, image.height as usize);
    let inked =
        |row: usize| (0..width).any(|column| image.rgba[(row * width + column) * 4 + 3] >= 128);
    let lowest = (0..height).rev().find(|row| inked(*row)).expect("ink");
    // The image covers the layer's rectangle: its rows are that tall.
    layer.transform.ty + (lowest + 1) as f32 * layer.transform.d / height as f32
}

/// Spec 9.9: `bottomFraction` is the distance of the last baseline from the lower
/// edge, and `sizeFraction` the height of the em square. A caption of capitals,
/// drawn as an export draws it, stands on that line to the pixel, on one line and
/// on two; and the em square of the font it is drawn with is the package's size.
#[test]
fn captions_stand_on_the_baseline_and_at_the_size_the_package_states() {
    let (manifest, mut plan) = example();
    (plan.canvas.width, plan.canvas.height) = (1920, 1080);
    let captions = plan.captions.as_mut().unwrap();
    captions.style.size_fraction = 0.05;
    captions.style.bottom_fraction = 0.1;
    captions.style.outline_width = None;
    captions.cues[0].text = "HHHH EEEE".into();
    captions.cues[1].text = "HHHH\nEEEE TTTT".into();
    // Long enough for the editor to wrap it itself.
    captions.cues[2].text = "HEHE ".repeat(30).trim_end().to_owned();
    let imported = project(&plan, &sources(&manifest)).unwrap();
    let cues = &imported.project.timeline.captions.cues;
    for cue in cues {
        let baseline = drawn_baseline(&imported.project, cue.start);
        // Ink is quantized by glyph hinting and by raster placement. The exact
        // typographic baseline is checked separately below.

        assert!(
            (baseline - 972.0).abs() <= 2.0,
            "{:?}: the baseline is drawn at {baseline}",
            cue.text
        );
        let mut text = cue.style.text.clone();
        text.text.clone_from(&cue.text);
        let above = ct_draw::last_baseline_above_text_bottom(&text, 1920.0 * 0.9).unwrap();
        assert!((1080.0 - cue.style.margin - above - 972.0).abs() < 0.01);
        let em = ct_draw::text_em_size(&text, 1920.0 * 0.9).unwrap();
        println!(
            "caption of {} characters: baseline drawn at {baseline} (972 asked), em {em} (54 asked), margin {}",
            cue.text.chars().count(),
            cue.style.margin
        );
        assert!((em - 54.0).abs() < 0.5, "an em of {em} pixels");
        assert_eq!(cue.style.text.size, 54.0);
    }
    let kinds: Vec<_> = imported.notes.iter().map(|note| note.kind).collect();
    assert_eq!(kinds, [NoteKind::CaptionLanguage]);

    // A baseline on the lower edge itself: what hangs below it has no room, the
    // caption stands at the edge, and the import says so.
    plan.captions.as_mut().unwrap().style.bottom_fraction = 0.0;
    let imported = project(&plan, &sources(&manifest)).unwrap();
    let kinds: Vec<_> = imported.notes.iter().map(|note| note.kind).collect();
    assert_eq!(
        kinds,
        [NoteKind::CaptionLanguage, NoteKind::CaptionPlacement]
    );
    assert!(
        imported
            .project
            .timeline
            .captions
            .cues
            .iter()
            .all(|cue| cue.style.margin == 0.0)
    );
}
