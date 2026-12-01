use super::*;

#[test]
fn a_separate_owners_held_old_compute_cannot_replace_current_persisted_data() {
    let fixture = Fixture::new();
    let old = fixture.cache();
    let source = fixture.source.clone();
    let held = Held::launch(move |entered, release| {
        old.waveform(&source, 1, 100, || {
            entered.send(()).unwrap();
            release
                .recv_timeout(std::time::Duration::from_secs(8))
                .expect("test releases held compute before watchdog");
            waveform(7)
        })
    });
    let started = held.entered();
    if !started {
        drop(held);
        panic!("old compute reached its actual cache boundary");
    }
    fixture.rewrite_equal_stamp();
    let current = fixture.cache();
    let ticket = current.refresh_ticket(&fixture.source);
    let fresh =
        current.waveform_with_ticket(&fixture.source, 1, 100, Some(&ticket), || waveform(9));
    let old_result = held.finish();
    let reopened = fixture.cache();
    let saved = reopened.waveform(&fixture.source, 1, 100, || panic!("new data persisted"));
    assert_eq!(
        old_result.unwrap().peaks[0],
        7,
        "obsolete caller may finish its own work"
    );
    assert_eq!(fresh.unwrap().peaks[0], 9);
    assert_eq!(
        saved.unwrap().peaks[0],
        9,
        "old writer must not overwrite the current disk key"
    );
}

#[test]
fn a_separate_owners_admitted_old_rename_cannot_replace_current_persisted_data() {
    let fixture = Fixture::new();
    let old = fixture.cache();
    let source = fixture.source.clone();
    let held = Held::launch(move |entered, release| {
        let release = Mutex::new(release);
        *old.before_persist.lock().unwrap() = Some(Arc::new(move || {
            entered.send(()).unwrap();
            release
                .lock()
                .unwrap()
                .recv_timeout(std::time::Duration::from_secs(8))
                .expect("test releases admitted rename before watchdog");
        }));
        old.waveform(&source, 1, 100, || waveform(7))
    });
    let started = held.entered();
    if !started {
        drop(held);
        panic!("old persist passed the real admission check");
    }
    fixture.rewrite_equal_stamp();
    let current = fixture.cache();
    let ticket = current.refresh_ticket(&fixture.source);
    let fresh =
        current.waveform_with_ticket(&fixture.source, 1, 100, Some(&ticket), || waveform(9));
    let old_result = held.finish();
    let reopened = fixture.cache();
    let saved = reopened.waveform(&fixture.source, 1, 100, || {
        panic!("current key remains reachable")
    });
    assert_eq!(old_result.unwrap().peaks[0], 7);
    assert_eq!(fresh.unwrap().peaks[0], 9);
    assert_eq!(
        saved.unwrap().peaks[0],
        9,
        "late admitted rename must remain in the obsolete namespace"
    );
}
