use super::*;

pub(super) fn run() {
    const TARGET: usize = 40;
    host_fonts();
    let mut h = fresh();
    let fixture = Fixture::install(&mut h, 128);
    let address = fixture.address(TARGET);
    ct_app::ui::markers::open(app(&mut h));
    h.remove_cursor();
    settle(&mut h);
    let first_name = fixture.row_label(&mut h, &fixture.root_address());
    let second_name = fixture.row_label(&mut h, &fixture.address(0));
    let first = painted_row(&h, &first_name).unwrap();
    let second = painted_row(&h, &second_name).unwrap();
    let clip = clip_of(&h, &first_name);
    let pitch = second.top() - first.top();
    assert!(pitch > first.height() && clip.contains_rect(first.shrink(0.5)));
    // One root marker precedes the clip's rows. Derive the scroll from measured
    // widget geometry while the entire fixture is still ASCII.
    let offset = first.top() + (TARGET + 1) as f32 * pitch - (clip.bottom() + 1.0);
    assert!(offset > 0.0);
    wheel(&mut h, first.center(), -offset);
    let ascii = fixture.row_label(&mut h, &address);
    for _ in 0..4 {
        let row = h.get_by_role_and_label(Role::Button, &ascii).rect();
        if row.top() >= clip.bottom() && row.top() < clip.bottom() + pitch {
            break;
        }
        wheel(&mut h, clip.center(), clip.bottom() + 1.0 - row.top());
    }
    let row = h.get_by_role_and_label(Role::Button, &ascii).rect();
    assert!(
        row.top() >= clip.bottom() && row.top() < clip.bottom() + pitch && !clip.intersects(row),
        "fixture must reach the actual allocated fully clipped overscan row: {row:?}, clip {clip:?}"
    );
    assert!(painted_row(&h, &ascii).is_none());
    assert_unloaded(&h, "ASCII overscan geometry preparation");
    rename(&mut h, &address, Time::from_seconds(90.0), CJK);
    let before = Snapshot::take(&mut h);
    settle(&mut h);
    let full = fixture.row_label(&mut h, &address);
    let row = h.get_by_role_and_label(Role::Button, &full).rect();
    assert!(
        row.top() >= clip.bottom() && row.top() < clip.bottom() + pitch && !clip.intersects(row)
    );
    assert!(painted_row(&h, &full).is_none());
    assert_unloaded(
        &h,
        "fully clipped marker overscan must not request optional fonts",
    );
    before.assert_same(&mut h);
    wheel(&mut h, clip.center(), -2.0 * pitch);
    settle(&mut h);
    assert!(
        painted_row(&h, &full).is_some(),
        "actual scrolling reveals the same marker row"
    );
    glyphs(&h, "the marker row after actual visible reveal");
    before.assert_same(&mut h);
    assert_eq!(
        fixture.marker(&mut h, &address),
        (Time::from_seconds(90.0), CJK.to_owned())
    );
    assert!(app(&mut h).state.markers.selected.is_none());
}
