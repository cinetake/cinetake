use ct_model::transition::TransitionKind;
use ct_model::{
    Time,
    animation::Easing,
    transition::{Direction, PictureFrame, Role, Transition},
};

#[test]
fn extended_transition_kinds_round_trip_and_appear_in_the_catalog() {
    for json in [
        "\"Iris\"",
        "\"Blur\"",
        "{\"Cube\":\"Left\"}",
        "{\"PageFlip\":\"Left\"}",
    ] {
        let kind: TransitionKind = serde_json::from_str(json)
            .unwrap_or_else(|error| panic!("missing transition {json}: {error}"));
        assert_eq!(serde_json::to_string(&kind).unwrap(), json);
        assert!(
            TransitionKind::ALL
                .iter()
                .any(|entry| entry.same_family(kind))
        );
    }
}

#[test]
fn legacy_easing_is_omitted_and_explicit_curves_reach_both_endpoints() {
    let old: Transition = serde_json::from_str(r#"{"kind":"Fade","duration":1000000}"#).unwrap();
    assert_eq!(old.easing, None);
    assert!(!serde_json::to_string(&old).unwrap().contains("easing"));
    for kind in TransitionKind::ALL {
        for role in [Role::Incoming, Role::Outgoing] {
            let legacy = Transition {
                kind,
                duration: Time::from_seconds(1.0),
                easing: None,
            };
            for p in [0.0, 0.125, 0.5, 0.875, 1.0] {
                assert_eq!(legacy.effect(role, p, true), kind.effect(role, p, true));
            }
            for easing in Easing::ALL {
                let transition = Transition {
                    easing: Some(easing),
                    ..legacy
                };
                for p in [0.0, 1.0] {
                    assert_eq!(
                        transition.effect(role, p, true),
                        kind.effect(role, p, true),
                        "{kind:?} {role:?} {easing:?} {p}"
                    );
                }
            }
        }
    }
    let linear = Transition {
        kind: TransitionKind::Fade,
        duration: Time::from_seconds(1.0),
        easing: Some(Easing::Linear),
    };
    assert_eq!(linear.effect(Role::Incoming, 0.25, false).opacity, 0.25);
    assert_ne!(
        linear.effect(Role::Incoming, 0.25, false).opacity,
        old.effect(Role::Incoming, 0.25, false).opacity
    );
}

#[test]
fn picture_transitions_are_finite_directional_and_exact_at_single_edges() {
    for kind in [
        TransitionKind::Iris,
        TransitionKind::Blur,
        TransitionKind::Cube(Direction::Left),
        TransitionKind::PageFlip(Direction::Left),
    ] {
        for direction in Direction::ALL {
            let kind = kind.with_direction(direction);
            for role in [Role::Incoming, Role::Outgoing] {
                let hidden = if role == Role::Incoming { 0.0 } else { 1.0 };
                assert_eq!(
                    kind.effect(role, hidden, false)
                        .picture
                        .unwrap()
                        .frame()
                        .opacity,
                    0.0
                );
                assert_eq!(
                    kind.effect(role, 1.0 - hidden, false)
                        .picture
                        .unwrap()
                        .frame(),
                    PictureFrame::default()
                );
                for p in [0.001, 0.25, 0.5, 0.75, 0.999] {
                    let frame = kind.effect(role, p, false).picture.unwrap().frame();
                    assert!((0.0..=1.0).contains(&frame.opacity));
                    assert!(frame.blur.is_finite());
                    if let Some(quad) = frame.quad {
                        assert!(
                            quad.into_iter()
                                .flatten()
                                .all(|coordinate| coordinate.is_finite()
                                    && (0.0..=1.0).contains(&coordinate))
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn page_directions_have_four_distinct_hinges() {
    let quads = Direction::ALL.map(|direction| {
        TransitionKind::PageFlip(direction)
            .effect(Role::Outgoing, 0.5, false)
            .picture
            .unwrap()
            .frame()
            .quad
            .unwrap()
    });
    assert_eq!([quads[0][0][0], quads[0][3][0]], [0.0; 2], "left hinge");
    assert_eq!([quads[1][1][0], quads[1][2][0]], [1.0; 2], "right hinge");
    assert_eq!([quads[2][0][1], quads[2][1][1]], [0.0; 2], "top hinge");
    assert_eq!([quads[3][2][1], quads[3][3][1]], [1.0; 2], "bottom hinge");
}

#[test]
fn cube_faces_share_a_convex_front_crease_in_every_direction() {
    for direction in Direction::ALL {
        for progress in [0.25, 0.5, 0.75] {
            let kind = TransitionKind::Cube(direction);
            let outgoing = kind
                .effect(Role::Outgoing, progress, true)
                .picture
                .unwrap()
                .frame()
                .quad
                .unwrap();
            let incoming = kind
                .effect(Role::Incoming, progress, true)
                .picture
                .unwrap()
                .frame()
                .quad
                .unwrap();
            let (out_edge, in_edge, axis) = match direction {
                Direction::Left => ([1, 2], [0, 3], 1),
                Direction::Right => ([0, 3], [1, 2], 1),
                Direction::Up => ([3, 2], [0, 1], 0),
                Direction::Down => ([0, 1], [3, 2], 0),
            };
            assert_eq!(
                outgoing[out_edge[0]], incoming[in_edge[0]],
                "shared crease {direction:?}"
            );
            assert_eq!(
                outgoing[out_edge[1]], incoming[in_edge[1]],
                "shared crease {direction:?}"
            );
            assert_eq!(
                [outgoing[out_edge[0]][axis], outgoing[out_edge[1]][axis]],
                [0.0, 1.0],
                "the front crease spans the full picture {direction:?}"
            );
            for (quad, edge) in [(outgoing, out_edge), (incoming, in_edge)] {
                for (index, point) in quad.into_iter().enumerate() {
                    if !edge.contains(&index) {
                        assert!(
                            point[axis] > 0.0 && point[axis] < 1.0,
                            "outer corners recede behind the front crease {direction:?}"
                        );
                    }
                }
            }
        }
    }
}
