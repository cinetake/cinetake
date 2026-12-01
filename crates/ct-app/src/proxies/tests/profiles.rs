//! Profile changes are representation changes, never source reloads.
use super::*;

#[test]
fn successful_profile_changes_replace_all_aliases_without_refreshing_the_source() {
    let mut fixture = Fixture::new();
    let mut alias = fixture.project.media[0].clone();
    alias.id = MediaId(2);
    fixture.project.media.push(alias);
    fixture.library.reset_for(&fixture.project);
    fixture.settle_library();
    let before = fixture.project.clone();
    let request = fixture.request(1);
    let mut manager = Manager::default();
    fixture.generate(&mut manager, 1);
    let mut previous = manager.proxy(MediaId(1), 0).unwrap();
    for profile in [Profile::P360, Profile::P1080, Profile::P720] {
        manager
            .start_with_profile(
                fixture.library.proxy_cache(),
                fixture.request(1),
                profile,
                Arc::new(|| {}),
            )
            .unwrap();
        // Published leases remain available throughout replacement generation.
        assert_eq!(manager.proxy(MediaId(1), 0), Some(previous.clone()));
        fixture.finish(&mut manager, 1);
        let next = manager.proxy(MediaId(1), 0).unwrap();
        assert_ne!(next, previous);
        assert_eq!(manager.proxy(MediaId(2), 0), Some(next.clone()));
        assert_eq!(manager.profile(MediaId(1)), Some(profile));
        assert_eq!(manager.profile(MediaId(2)), Some(profile));
        assert_eq!(fixture.request(1).generation, request.generation);
        assert!(fixture.request(1).refresh.is_none());
        assert_eq!(fixture.project, before);
        previous = next;
    }
    drop(previous);
    fixture.close(manager);
}

#[test]
fn cancelled_or_failed_profile_change_retains_the_old_ready_proxy() {
    let mut fixture = Fixture::new();
    let mut manager = Manager::default();
    fixture.generate(&mut manager, 1);
    let previous = manager.proxy(MediaId(1), 0).unwrap();
    let generation = fixture.request(1).generation;
    for cancel in [true, false] {
        let (entered, began) = crossbeam_channel::bounded(1);
        let (release, resume) = crossbeam_channel::bounded(1);
        manager.before_work = Some(Arc::new(move || {
            entered.send(()).unwrap();
            resume.recv_timeout(Duration::from_secs(10)).unwrap();
        }));
        manager
            .start_with_profile(
                fixture.library.proxy_cache(),
                fixture.request(1),
                Profile::P1080,
                Arc::new(|| {}),
            )
            .unwrap();
        let started = began.recv_timeout(Duration::from_secs(5)).is_ok();
        let old_during_job = manager.proxy(MediaId(1), 0);
        let source = fixture.project.media[0].path.clone();
        let hidden = source.with_extension("held");
        if cancel {
            manager.cancel();
        } else {
            // Remove only this generated fixture from the native worker's path.
            std::fs::rename(&source, &hidden).unwrap();
        }
        release.send(()).unwrap();
        fixture.finish(&mut manager, 1);
        if !cancel {
            std::fs::rename(&hidden, &source).unwrap();
        }
        // Native work has retired and the fixture is restored before assertions.
        assert!(started);
        assert_eq!(old_during_job, Some(previous.clone()));
        assert!(if cancel {
            manager.status(MediaId(1)) == Status::Cancelled
        } else {
            matches!(manager.status(MediaId(1)), Status::Failed(_))
        });
        assert_eq!(manager.proxy(MediaId(1), 0), Some(previous.clone()));
        assert_eq!(manager.profile(MediaId(1)), Some(Profile::P720));
        assert_eq!(fixture.request(1).generation, generation);
        assert!(fixture.request(1).refresh.is_none());
    }
    manager.before_work = None;
    drop(previous);
    fixture.close(manager);
}
