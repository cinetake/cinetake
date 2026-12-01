use super::*;
use crate::automation::protocol::*;
use serde_json::json;

#[test]
fn matte_wire_is_closed_required_raw_and_older_outer_omission_remains_unavailable() {
    let old = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
    let row: ClipInfo = serde_json::from_value(old.clone()).unwrap();
    assert_eq!(row.matte, None);
    assert_eq!(serde_json::to_value(row).unwrap(), old);
    for mode in ["alpha", "alpha_inverted", "luma", "luma_inverted"] {
        for id in ["0", "9", "18446744073709551615"] {
            for (kind, field) in [("track", "track"), ("media", "media")] {
                let mut wire = json!({"kind":kind,"mode":mode});
                wire[field] = json!(id);
                let parsed: ClipMatteInfo = serde_json::from_value(wire.clone()).unwrap();
                assert_eq!(serde_json::to_value(parsed).unwrap(), wire);
                for required in ["kind", field, "mode"] {
                    let mut missing = wire.clone();
                    missing.as_object_mut().unwrap().remove(required);
                    assert!(serde_json::from_value::<ClipMatteInfo>(missing).is_err());
                }
                for bad in [
                    json!(0),
                    json!(null),
                    json!("00"),
                    json!("+0"),
                    json!("-0"),
                    json!("-1"),
                    json!("1.0"),
                    json!("18446744073709551616"),
                ] {
                    let mut invalid = wire.clone();
                    invalid[field] = bad;
                    assert!(serde_json::from_value::<ClipMatteInfo>(invalid).is_err());
                }
                for bad in [
                    json!(0),
                    json!(null),
                    json!("Alpha"),
                    json!("alpha-inverted"),
                    json!(" luma"),
                    json!({"alpha":null}),
                    json!("unknown"),
                ] {
                    let mut invalid = wire.clone();
                    invalid["mode"] = bad;
                    assert!(serde_json::from_value::<ClipMatteInfo>(invalid).is_err());
                }
                for extra in [
                    "path",
                    "name",
                    "ready",
                    "renderable",
                    if kind == "track" { "media" } else { "track" },
                ] {
                    let mut invalid = wire.clone();
                    invalid[extra] = json!("0");
                    assert!(serde_json::from_value::<ClipMatteInfo>(invalid).is_err());
                }
            }
        }
    }
    let none = json!({"kind":"none"});
    assert_eq!(
        serde_json::to_value(serde_json::from_value::<ClipMatteInfo>(none.clone()).unwrap())
            .unwrap(),
        none
    );
    for field in ["track", "media", "mode"] {
        let mut invalid = none.clone();
        invalid[field] = json!("0");
        assert!(serde_json::from_value::<ClipMatteInfo>(invalid).is_err());
    }
    assert!(serde_json::from_value::<ClipMatteInfo>(json!({"kind":"invalid"})).is_err());
    let mut present = old;
    present["matte"] = none;
    let decoded: ClipInfo = serde_json::from_value(present.clone()).unwrap();
    assert_eq!(decoded.matte, Some(ClipMatteInfo::None {}));
    assert_eq!(serde_json::to_value(decoded).unwrap(), present);
}

#[test]
fn raw_matte_sources_modes_and_legacy_audio_clocks_copy_without_reference_validation_or_history() {
    use crate::{EditorApp, automation::session::Session, settings::Settings};
    use ct_model::{
        Clip, ClipSource, MediaId, Time, Timeline, TrackId,
        matte::{Matte, MatteMode, MatteSource},
    };
    use egui::Context;

    if crate::isolated_ui_test::run() {
        return;
    }
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    app.doc.editor.apply_root_untracked(|project| {
        project.timeline = Timeline::with_tracks(1);
        project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_millis(2000),
                    ClipSource::Color([1, 2, 3, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        let clip = &mut project.timeline.tracks[0].clips[0];
        clip.source = ClipSource::Media {
            media: MediaId(902),
            video_stream: None,
            audio_stream: Some(7),
        };
        clip.start = Time(-13);
        clip.duration = Time(-7);
        clip.source_in = Time(-99);
        clip.source_len = Some(Time(-100));
        clip.transform.opacity.value = f32::from_bits(0x7fc00029);
        project.timeline.tracks[0].locked = true;
    });
    let owner = app.doc.editor.owner();
    let mut session = Session::new(&app, "owned-clip-matte-read-fixture".into()).unwrap();
    let mut sequence = 1;
    for (mode, label) in
        MatteMode::ALL
            .into_iter()
            .zip(["alpha", "alpha_inverted", "luma", "luma_inverted"])
    {
        for source in [
            None,
            Some(MatteSource::Track(TrackId(0))),
            Some(MatteSource::Track(TrackId(9))),
            Some(MatteSource::Track(TrackId(u64::MAX))),
            Some(MatteSource::Media(MediaId(0))),
            Some(MatteSource::Media(MediaId(9))),
            Some(MatteSource::Media(MediaId(u64::MAX))),
        ] {
            let saved = source.map(|source| Matte { source, mode });
            app.doc.editor.apply_root_untracked(|project| {
                project.timeline.tracks[0].clips[0].effects.matte = saved
            });
            let before = serde_json::to_vec(app.root_project()).unwrap();
            let history = (
                app.doc.editor.revision(),
                app.doc.editor.undo_id(),
                app.doc.editor.redo_id(),
                app.doc.is_dirty(),
                app.doc.editor.identity_epoch(),
            );
            let request = Request {
                version: API_VERSION,
                sequence: U64(sequence),
                document: Some(session.document_ref(&app)),
                command: Command::Inspect {
                    clip_offset: U64(0),
                    marker_offset: U64(0),
                    limit: 1,
                },
            };
            sequence += 1;
            let Outcome::Inspection(read) =
                session.dispatch(&mut app, &ctx, request).result.unwrap()
            else {
                panic!("raw matte Inspect")
            };
            let expected = match source {
                None => json!({"kind":"none"}),
                Some(MatteSource::Track(track)) => {
                    json!({"kind":"track","track":track.0.to_string(),"mode":label})
                }
                Some(MatteSource::Media(media)) => {
                    json!({"kind":"media","media":media.0.to_string(),"mode":label})
                }
            };
            assert_eq!(
                serde_json::to_value(&read.clips[0].matte).unwrap(),
                expected
            );
            assert_eq!(read.clips[0].start, I64(-13));
            assert_eq!(read.clips[0].duration, I64(-7));
            assert!(read.clips[0].locked);
            assert_eq!(serde_json::to_vec(app.root_project()).unwrap(), before);
            assert_eq!(
                (
                    app.doc.editor.revision(),
                    app.doc.editor.undo_id(),
                    app.doc.editor.redo_id(),
                    app.doc.is_dirty(),
                    app.doc.editor.identity_epoch()
                ),
                history
            );
            assert_eq!(app.doc.editor.owner(), owner);
            assert_eq!(
                app.project().timeline.tracks[0].clips[0].effects.matte,
                saved
            );
            assert_eq!(
                app.project().timeline.tracks[0].clips[0]
                    .transform
                    .opacity
                    .value
                    .to_bits(),
                0x7fc00029
            );
        }
    }
}
