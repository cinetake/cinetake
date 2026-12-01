use super::*;
use crate::automation::protocol::{Outcome, U64};
use serde_json::json;

#[test]
fn frame_png_profile_is_a_strict_string_and_retains_existing_grants() {
    for (profile, name) in [
        (ExportGrantProfile::SoftwareMp4, "software_mp4"),
        (ExportGrantProfile::OfflineHtml, "offline_html"),
        (ExportGrantProfile::Scorm12Preview, "scorm12_preview"),
        (ExportGrantProfile::FramePng, "frame_png"),
    ] {
        assert_eq!(serde_json::to_value(profile).unwrap(), json!(name));
        assert_eq!(
            serde_json::from_value::<ExportGrantProfile>(json!(name)).unwrap(),
            profile
        );
    }
    for invalid in [
        json!(null),
        json!(false),
        json!(0),
        json!(["frame_png"]),
        json!({"frame_png": null}),
        json!("FramePng"),
        json!("frame_png "),
        json!("png"),
    ] {
        assert!(serde_json::from_value::<ExportGrantProfile>(invalid).is_err());
    }
    let wire = json!({
        "kind": "grants", "save": null, "export": "7", "export_profile": "frame_png",
        "project": null, "media": null, "recording": null
    });
    let grant: Outcome = serde_json::from_value(wire.clone()).unwrap();
    assert!(matches!(
        grant,
        Outcome::Grants {
            export: Some(U64(7)),
            export_profile: Some(ExportGrantProfile::FramePng),
            ..
        }
    ));
    assert_eq!(serde_json::to_value(grant).unwrap(), wire);
    let mut legacy = wire;
    legacy.as_object_mut().unwrap().remove("export_profile");
    let old: Outcome = serde_json::from_value(legacy.clone()).unwrap();
    assert!(matches!(
        old,
        Outcome::Grants {
            export_profile: None,
            ..
        }
    ));
    assert_eq!(serde_json::to_value(old).unwrap(), legacy);
}
