//! Used-only clipping persistence and bounded geometry/admission, no renderer.
use super::*;
use crate::svg::SvgArtwork;
use crate::{Clip, ClipSource, Group, Project, Time};
use std::sync::Arc;

const OLD: &str = r#"{"name":"old","viewport":[16,8],"shapes":[{"path":[{"Move":[0.0,0.0]},{"Line":[16.0,0.0]},{"Line":[16.0,8.0]},{"Line":[0.0,8.0]},"Close"],"transform":[1.0,0.0,0.0,1.0,0.0,0.0],"fill":{"paint":{"original":[255,0,0,255],"opacity":1.0},"even_odd":false},"stroke":null}]}"#;
fn artwork() -> SvgArtwork {
    serde_json::from_str(OLD).unwrap()
}
fn project(art: SvgArtwork) -> Project {
    let mut project = Project::default();
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(1000),
                ClipSource::Svg(Arc::new(art)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project
}

#[test]
fn clip_rect42_used_only_nested_bounded_indices_local_f32_and_affine_refuse_without_repair() {
    let old = artwork();
    assert!(old.clip_rects.is_empty());
    assert_eq!(serde_json::to_string(&old).unwrap(), OLD);
    let old_project = project(old.clone());
    let old_bytes = old_project.to_json(None).unwrap();
    assert_eq!(old_project.required_version(), 21);
    let clip = SvgClipRect {
        shape: 0,
        rect: [2.0, 1.0, 4.0, 4.0],
    };
    clip.validate().unwrap();
    let mut art = old.clone();
    art.clip_rects.push(clip);
    art.validate().unwrap();
    assert!(art.uses_clip_rects());
    let inner = project(art.clone());
    assert_eq!(inner.required_version(), 42);
    let mut nested = Project::default();
    nested
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(1000),
                ClipSource::Group(Box::new(Group::new(inner.timeline))),
                Time::ZERO,
                Some(Time::from_millis(1000)),
            ),
        )
        .unwrap();
    let saved = nested.to_json(None).unwrap();
    assert_eq!(nested.required_version(), 42);
    assert_eq!(Project::from_json(&saved, None).unwrap(), nested);
    let mut lower: serde_json::Value = serde_json::from_str(&saved).unwrap();
    lower["version"] = 41.into();
    assert!(
        Project::from_json(&lower.to_string(), None)
            .unwrap_err()
            .to_string()
            .contains("rectangle clips require format 42")
    );
    let mut wire: serde_json::Value = serde_json::from_str(OLD).unwrap();
    wire["clip_rects"] = serde_json::Value::Null;
    assert!(serde_json::from_value::<SvgArtwork>(wire.clone()).is_err());
    wire["clip_rects"] = serde_json::json!(vec![clip; MAX_SVG_SHAPES + 1]);
    assert!(serde_json::from_value::<SvgArtwork>(wire).is_err());
    for bad in [
        r#"{"shape":0,"rect":[0,0,1]}"#,
        r#"{"shape":0,"rect":[0,0,1,1,1]}"#,
        r#"{"shape":0,"rect":[0,0,1,1],"extra":0}"#,
        r#"{"shape":-1,"rect":[0,0,1,1]}"#,
    ] {
        assert!(serde_json::from_str::<SvgClipRect>(bad).is_err());
    }
    for rect in [
        [0.0, 0.0, 0.0, 1.0],
        [0.0, 0.0, 1.0, -1.0],
        [f64::NAN, 0.0, 1.0, 1.0],
        [0.0, 0.0, f64::INFINITY, 1.0],
        [999_999.0, 0.0, 2.0, 1.0],
        [100_000.0, 0.0, 0.001, 1.0],
    ] {
        assert!(
            SvgClipRect { shape: 0, rect }.validate().is_err(),
            "{rect:?}"
        );
    }
    let outside = SvgClipRect {
        shape: 0,
        rect: [100.0, 100.0, 4.0, 4.0],
    };
    outside.validate().unwrap();
    let mut two = art.clone();
    two.shapes.push(two.shapes[0].clone());
    for records in [
        vec![clip, clip],
        vec![SvgClipRect { shape: 1, ..clip }, clip],
        vec![SvgClipRect {
            shape: usize::MAX,
            ..clip
        }],
    ] {
        two.clip_rects = records;
        assert!(two.validate().is_err());
    }
    for transform in [
        [0.0; 6],
        [1.0, 1.0, 1.0, 1.0, 0.0, 0.0],
        [1e-45, 0.0, 0.0, 1e-45, 0.0, 0.0],
    ] {
        let mut bad = art.clone();
        bad.shapes[0].transform = transform;
        assert!(bad.validate().is_err());
        bad.clip_rects.clear();
        assert!(
            bad.validate().is_ok(),
            "the old unclipped solid domain stays unchanged"
        );
    }
    let mut collapsed = art.clone();
    collapsed.clip_rects[0].rect = [0.0, 0.0, 0.001, 1.0];
    collapsed.shapes[0].transform = [1.0, 0.0, 0.0, 1.0, 1_000_000.0, 0.0];
    assert!(
        collapsed.validate().is_err(),
        "positive local extent can collapse after actual f32 translation"
    );
    art.clip_rects.clear();
    assert_eq!(project(art).to_json(None).unwrap(), old_bytes);
}
