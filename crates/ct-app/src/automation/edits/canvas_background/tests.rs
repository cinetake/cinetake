use super::*;
#[test]
fn canvas_background_changes_only_saved_color_and_every_root_track_guards_even_equality() {
    let mut project = Project::default();
    project.timeline = ct_model::Timeline::with_tracks(3);
    project.settings.background = [7, 19, 31, 0];
    let original = project.clone();
    for rgba in [[0, 0, 0, 0], [255, 255, 255, 255], [43, 59, 71, 127]] {
        let mut actual = original.clone();
        set(&mut actual, rgba).unwrap();
        let mut expected = original.clone();
        expected.settings.background = rgba;
        assert_eq!(actual, expected);
        set(&mut actual, rgba).unwrap();
        assert_eq!(actual, expected);
    }
    for track in 0..3 {
        let mut actual = original.clone();
        actual.timeline.tracks[track].locked = true;
        let before = actual.clone();
        assert_eq!(
            set(&mut actual, original.settings.background),
            Err(EditError::Locked)
        );
        assert_eq!(actual, before);
    }
}
