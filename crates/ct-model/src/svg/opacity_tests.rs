use super::*;
use crate::{Clip, ClipSource, Project, Time};
use std::sync::Arc;

fn artwork() -> SvgArtwork {
    let source = r#"{"name":"old","viewport":[16,8],"shapes":[{"path":[{"Move":[1.0,1.0]},{"Line":[7.0,1.0]},{"Line":[7.0,7.0]}],"transform":[1.0,0.0,0.0,1.0,0.0,0.0],"fill":{"paint":{"original":[255,0,0,255],"opacity":1.0},"even_odd":false},"stroke":null}]}"#;
    let art: SvgArtwork = serde_json::from_str(source).unwrap();
    assert_eq!(serde_json::to_string(&art).unwrap(), source);
    art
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
fn opacity_ranges_are_used_only_versioned_and_bounded_before_raster_access() {
    let mut art = artwork();
    assert!(art.opacity_groups.is_empty());
    assert_eq!(project(art.clone()).required_version(), 21);
    art.opacity_groups.push(SvgOpacityGroup {
        first_shape: 0,
        end_shape: 1,
        opacity: 0.5,
    });
    art.validate().unwrap();
    let saved_project = project(art.clone());
    assert_eq!(saved_project.required_version(), 30);
    let saved = saved_project.to_json(None).unwrap();
    assert_eq!(Project::from_json(&saved, None).unwrap(), saved_project);
    let mut dashed = art.clone();
    dashed.shapes[0].stroke = Some(SvgStroke {
        paint: SvgPaint {
            gradient: None,
            original: [0, 0, 255, 255],
            override_color: None,
            opacity: 1.0,
        },
        width: 1.0,
        cap: SvgCap::Butt,
        join: SvgJoin::Miter,
        miter_limit: 4.0,
        dash: Some(SvgDash::new(&[2.0, 2.0], 0.0).unwrap()),
    });
    assert_eq!(project(dashed.clone()).required_version(), 30);
    dashed.opacity_groups.clear();
    assert_eq!(project(dashed).required_version(), 29);
    for group in [
        SvgOpacityGroup {
            first_shape: 0,
            end_shape: 0,
            opacity: 0.5,
        },
        SvgOpacityGroup {
            first_shape: 1,
            end_shape: 2,
            opacity: 0.5,
        },
        SvgOpacityGroup {
            first_shape: 0,
            end_shape: 1,
            opacity: f64::NAN,
        },
        SvgOpacityGroup {
            first_shape: 0,
            end_shape: 1,
            opacity: 1.1,
        },
        SvgOpacityGroup {
            first_shape: 0,
            end_shape: 1,
            opacity: -0.1,
        },
    ] {
        let mut invalid = art.clone();
        invalid.opacity_groups = vec![group];
        assert!(invalid.validate().is_err());
    }
    let mut overlap = art.clone();
    overlap.shapes.push(overlap.shapes[0].clone());
    overlap
        .opacity_groups
        .push(overlap.opacity_groups[0].clone());
    assert!(overlap.validate().is_err());
    overlap.opacity_groups[0] = SvgOpacityGroup {
        first_shape: 1,
        end_shape: 2,
        opacity: 0.5,
    };
    assert!(
        overlap.validate().is_err(),
        "out-of-order disjoint ranges refuse too"
    );
    let too_many = format!(
        r#"{{"name":"many","viewport":[16,8],"shapes":[],"opacity_groups":[{}]}}"#,
        std::iter::repeat_n(r#"{"first_shape":0,"end_shape":1,"opacity":0.5}"#, 513)
            .collect::<Vec<_>>()
            .join(",")
    );
    assert!(serde_json::from_str::<SvgArtwork>(&too_many).is_err());
    assert!(
        serde_json::from_str::<SvgOpacityGroup>(
            r#"{"first_shape":0,"end_shape":1,"opacity":0.5,"extra":1}"#
        )
        .is_err()
    );
}
