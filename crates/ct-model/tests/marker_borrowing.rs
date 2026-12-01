//! Additional control for the new borrowed resolver; not runnable on the old API.

use ct_model::{Clip, ClipSource, Group, Time, Timeline};

#[test]
fn resolved_labels_borrow_the_exact_original_owner_at_every_address() {
    let same_text = "Equal labels are not equal owners";
    let mut child = Timeline::with_tracks(1);
    let child_clip = child
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(3000),
                ClipSource::Color([0, 0, 0, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    child
        .add_clip_marker(child_clip, Time::from_millis(1000), same_text)
        .unwrap();
    child.add_marker(Time::from_millis(1000), same_text);
    let mut root = Timeline::with_tracks(1);
    let wrapper = root
        .insert_clip(
            0,
            Clip::new(
                Time::from_millis(1000),
                Time::from_millis(3000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_millis(3000)),
            ),
        )
        .unwrap();
    root.add_clip_marker(wrapper, Time::from_millis(2000), same_text)
        .unwrap();
    root.add_marker(Time::from_millis(2000), same_text);
    root.validate().unwrap();
    let before = root.clone();
    let borrowed = root.resolved_marker_refs();
    assert_eq!(borrowed.len(), 4);
    for point in &borrowed {
        assert_eq!(
            (point.time, point.label),
            (Time::from_millis(2000), same_text)
        );
        let owner = root.at_path(&point.address.path).unwrap();
        let original = match point.address.clip {
            Some(clip) => owner
                .clip(clip)
                .unwrap()
                .markers
                .iter()
                .find(|m| m.id == point.address.id)
                .unwrap()
                .label
                .as_str(),
            None => owner
                .markers
                .iter()
                .find(|m| m.id == point.address.id)
                .unwrap()
                .label
                .as_str(),
        };
        assert!(
            std::ptr::eq(point.label, original),
            "borrowed label must refer to its actual original owner at {:?}",
            point.address
        );
    }
    for a in 0..borrowed.len() {
        for b in a + 1..borrowed.len() {
            assert_ne!(
                borrowed[a].label.as_ptr(),
                borrowed[b].label.as_ptr(),
                "equal-content labels remain separately owned"
            );
        }
    }
    let owned: Vec<_> = borrowed
        .into_iter()
        .map(|point| point.into_owned())
        .collect();
    assert_eq!(owned, root.resolved_markers());
    assert_eq!(root, before);
}
