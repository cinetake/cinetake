//! Monitor-sized formats use the existing canvas fields and validation limits.
use super::*;

macro_rules! preset_roundtrip {
    ($name:ident, $width:expr, $height:expr, $label:literal) => {
        #[test]
        fn $name() {
            let canvas = [$width, $height];
            let preset = CanvasPreset::for_canvas(canvas)
                .unwrap_or_else(|| panic!("missing canvas preset {canvas:?}"));
            assert_eq!(preset.canvas(), canvas);
            assert_eq!(preset.label(), $label);
            let mut project = Project::default();
            let version = project.required_version();
            let draft = FormatDraft {
                canvas,
                ..FormatDraft::from_project(&project)
            };
            assert_eq!(draft.validate(), Ok(()));
            draft.apply(&mut project).unwrap();
            assert_eq!(project.required_version(), version);
            let loaded = Project::from_json(&project.to_json(None).unwrap(), None).unwrap();
            assert_eq!(loaded, project);
            assert_eq!(
                CanvasPreset::for_canvas(loaded.settings.canvas),
                Some(preset)
            );
        }
    };
}

preset_roundtrip!(qhd_landscape, 2560, 1440, "project-format-landscape-1440");
preset_roundtrip!(wide_1200, 1920, 1200, "project-format-wide-1200");
preset_roundtrip!(wide_1600, 2560, 1600, "project-format-wide-1600");
preset_roundtrip!(ultrawide_1080, 2560, 1080, "project-format-ultrawide-1080");
preset_roundtrip!(ultrawide_1440, 3440, 1440, "project-format-ultrawide-1440");
preset_roundtrip!(ultrawide_1600, 3840, 1600, "project-format-ultrawide-1600");
preset_roundtrip!(superwide_1440, 5120, 1440, "project-format-superwide-1440");
preset_roundtrip!(ultrawide_2160, 5120, 2160, "project-format-ultrawide-2160");

#[test]
fn presets_have_unique_dimensions_and_labels_within_both_limits() {
    let mut dimensions = std::collections::HashSet::new();
    let mut labels = std::collections::HashSet::new();
    for preset in CanvasPreset::ALL {
        let [width, height] = preset.canvas();
        assert!(dimensions.insert([width, height]), "duplicate canvas");
        assert!(labels.insert(preset.label()), "duplicate preset label");
        assert!((2..=MAX_DIMENSION).contains(&width));
        assert!((2..=MAX_DIMENSION).contains(&height));
        assert!(u64::from(width) * u64::from(height) <= MAX_PIXELS);
    }
}

#[test]
fn dimension_and_pixel_limits_remain_independent_and_inclusive() {
    let project = Project::default();
    for (canvas, valid) in [
        ([MAX_DIMENSION, 2], true),
        ([2, MAX_DIMENSION], true),
        ([MAX_DIMENSION + 1, 2], false),
        ([2, MAX_DIMENSION + 1], false),
        ([8192, 4096], true),
        ([4096, 8192], true),
        ([8192, 4097], false),
        ([4097, 8192], false),
    ] {
        let draft = FormatDraft {
            canvas,
            ..FormatDraft::from_project(&project)
        };
        assert_eq!(draft.validate().is_ok(), valid, "{canvas:?}");
    }
    assert_eq!(8192 * 4096_u64, MAX_PIXELS);
}

#[test]
fn arbitrary_custom_dimensions_still_roundtrip_without_a_preset_or_version_change() {
    let mut project = Project::default();
    let version = project.required_version();
    let canvas = [3456, 1456];
    assert_eq!(CanvasPreset::for_canvas(canvas), None);
    FormatDraft {
        canvas,
        ..FormatDraft::from_project(&project)
    }
    .apply(&mut project)
    .unwrap();
    let loaded = Project::from_json(&project.to_json(None).unwrap(), None).unwrap();
    assert_eq!(loaded, project);
    assert_eq!(loaded.required_version(), version);
    assert_eq!(CanvasPreset::for_canvas(loaded.settings.canvas), None);
}
