use super::*;

pub(super) fn stale_popup() {
    let input = Input::new(4, false);
    let (mut h, id) = input.fresh(Language::English);
    app(&mut h).settings.show_properties = true;
    h.run_idle();
    open(&mut h);
    let before = Snapshot::take(&mut h);
    let second = option_label(&h, 2);
    // Queue a genuine pointer click against the old visible popup, then replace
    // its editor before the next frame consumes the event. Every numeric owner
    // component and every project byte remains equal across this replacement.
    h.get_by_role_and_label(Role::Button, &second).click();
    let a = app(&mut h);
    a.doc.editor = a.doc.editor.clone();
    before.check(&mut h);
    h.step();
    h.run_idle();
    before.check(&mut h);
    assert!(
        !egui::Popup::is_any_open(&h.ctx),
        "old popup ownership must be retired"
    );
    choose(&mut h, 2);
    before.changed(&mut h, &expected(&before.project, id, 2));

    // The public registered action runs after painting. Hide the open popup
    // through that actual queue, then require reopening to retire its old intent.
    // Do not inject an option click before the queued Hide has executed.
    open(&mut h);
    let hidden_before = Snapshot::take(&mut h);
    app(&mut h).state.run(Action::ToggleProperties);
    h.step();
    h.run_idle();
    assert!(!app(&mut h).settings.show_properties);
    hidden_before.check(&mut h);
    assert!(!egui::Popup::is_any_open(&h.ctx));
    assert!(
        h.query_by_role_and_label(Role::ComboBox, &label())
            .is_none()
    );
    app(&mut h).state.run(Action::ToggleProperties);
    h.run_idle();
    assert!(app(&mut h).settings.show_properties);
    assert!(!egui::Popup::is_any_open(&h.ctx));
    hidden_before.check(&mut h);
    choose(&mut h, 1);
    hidden_before.changed(&mut h, &expected(&hidden_before.project, id, 1));
    input.check();
    drop(h);
}

pub(super) fn locked_and_long() {
    let input = Input::new(61, false);
    let (mut h, id) = input.fresh(Language::English);
    assert!(
        app(&mut h).root_project().media[0].info.duration > Time::from_millis(60_000),
        "actual generated source is longer than P4's bound"
    );
    assert!(!review::can_start(app(&mut h)));
    app(&mut h).settings.show_properties = true;
    h.run_idle();
    let before = Snapshot::take(&mut h);
    choose(&mut h, 2);
    before.changed(&mut h, &expected(&before.project, id, 2));
    assert!(
        !review::can_start(app(&mut h)),
        "stream choice does not bypass complete-source recognition limit"
    );
    app(&mut h)
        .edit("Lock selected source track", |p| {
            let at = p.timeline.find(id).unwrap();
            p.timeline.tracks[at.track].locked = true;
            Ok(())
        })
        .unwrap();
    h.run_idle();
    let locked = Snapshot::take(&mut h);
    let combo_label = label();
    let combo = h.get_by_role_and_label(Role::ComboBox, &combo_label);
    assert!(
        combo.accesskit_node().is_disabled(),
        "locked selected source remains visibly read-only"
    );
    assert_eq!(combo.value(), Some(option(2)));
    combo.click();
    h.run_idle();
    locked.check(&mut h);
    assert!(!egui::Popup::is_any_open(&h.ctx));
    generate(&mut h);
    assert!(
        h.get_by_role_and_label(Role::ComboBox, &label())
            .accesskit_node()
            .is_disabled()
    );
    assert!(
        h.get_by_role_and_label(Role::Button, &ct_i18n::tr("cap-generate-start"))
            .accesskit_node()
            .is_disabled()
    );
    locked.check(&mut h);
    app(&mut h)
        .edit("Unlock selected source track", |p| {
            let at = p.timeline.find(id).unwrap();
            p.timeline.tracks[at.track].locked = false;
            Ok(())
        })
        .unwrap();
    h.run_idle();
    assert!(
        !h.get_by_role_and_label(Role::ComboBox, &label())
            .accesskit_node()
            .is_disabled()
    );
    assert!(
        h.get_by_role_and_label(Role::Button, &ct_i18n::tr("cap-generate-start"))
            .accesskit_node()
            .is_disabled()
    );
    let unlocked = Snapshot::take(&mut h);
    choose(&mut h, 1);
    unlocked.changed(&mut h, &expected(&unlocked.project, id, 1));
    assert!(!review::can_start(app(&mut h)));
    input.check();
    drop(h);
}
