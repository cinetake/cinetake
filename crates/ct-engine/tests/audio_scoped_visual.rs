//! Generated local sources reach real visual exports through independent pixels.
use ct_engine::export::render_frame;
use ct_model::Time;

#[path = "export_audio_levels/support.rs"]
mod output;

#[path = "audio_scoped_visual/mod.rs"]
mod fixture;
use fixture::{Case, assert_cells, column, expected, same};

#[path = "audio_scoped_visual/encoded.rs"]
mod encoded;

#[test]
fn three_visualizers_distinguish_composition_and_equal_id_sibling_sources() {
    let case = Case::new(false);
    assert_ne!(case.groups[0], case.groups[1]);
    let gpu = ct_render::headless_device().unwrap();
    let at = Time::from_millis(1_300);
    let signals = case.references(at);
    assert_eq!(signals[1].dominant(), [16, 20]);
    assert_eq!(signals[2].dominant(), [24, 31]);
    assert!((signals[1].peak[0] - 0.125).abs() < 0.00001);
    assert!((signals[2].peak[0] - 0.0625).abs() < 0.00001);
    for local in &signals[1..] {
        assert!((signals[0].peak[0] - local.peak[0]).abs() > 0.001);
    }
    for at in [at, Time::from_millis(1_600)] {
        let reference = expected(&case, at, &gpu);
        assert_cells(&reference);
        let actual = render_frame(&case.project, at, Case::SIZE, Some(&gpu)).unwrap();
        same(&actual, &reference, &format!("scoped frame at {at:?}"));
        assert_ne!(column(&actual, 1), column(&actual, 2));
    }
    case.finish();
}

#[test]
fn frozen_owner_holds_the_local_visuals_while_outer_and_sibling_clocks_advance() {
    let case = Case::new(true);
    let gpu = ct_render::headless_device().unwrap();
    let mut frames = Vec::new();
    for at in [Time::from_millis(900), Time::from_millis(1_600)] {
        let actual = render_frame(&case.project, at, Case::SIZE, Some(&gpu)).unwrap();
        same(&actual, &expected(&case, at, &gpu), "frozen local owner");
        frames.push(actual);
    }
    assert_eq!(column(&frames[0], 1), column(&frames[1], 1));
    assert_ne!(column(&frames[0], 0), column(&frames[1], 0));
    assert_ne!(column(&frames[0], 2), column(&frames[1], 2));
    case.finish();
}

#[path = "audio_scoped_visual/preview.rs"]
mod preview;

#[path = "audio_scoped_visual/edge_cases.rs"]
mod edge_cases;

#[test]
fn omitted_group_source_length_preserves_existing_visual_rendering() {
    let gpu = ct_render::headless_device().unwrap();
    let case = Case::new(false);
    let mut project = case.project.clone();
    for track in &mut project.timeline.tracks {
        for clip in &mut track.clips {
            if matches!(clip.source, ct_model::ClipSource::Group(_)) {
                clip.source_len = None;
            }
        }
    }
    // The low-level renderer also supports unspecified group source lengths.
    let at = Time::from_millis(1300);
    let actual = render_frame(&project, at, Case::SIZE, Some(&gpu)).unwrap();
    same(&actual, &expected(&case, at, &gpu), "omitted group length");
    case.finish();
}
