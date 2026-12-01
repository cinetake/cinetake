use super::*;
use crate::recovery::startup_fixture::Fixture;
use std::cell::Cell;

mod fixture;
use fixture::Case;

#[test]
fn failed_marker_sync_leaves_the_same_offer_and_all_original_bytes_visible() {
    let case = Case::new("dismiss-sync-failure");
    let before = case.entries();
    let error = dismiss_with(&case.fixture.registry, &case.id, |_| {
        Err(io::Error::other("owned injected marker sync failure"))
    })
    .unwrap_err();
    assert_eq!(error.to_string(), "owned injected marker sync failure");
    assert!(
        !case.dir().join(DISMISSED).exists(),
        "failed flush must not publish dismissal"
    );
    case.assert_offer_and_originals();
    assert_eq!(
        case.entries(),
        before,
        "failed flush must clean only its temporary marker"
    );
    // The failed attempt must release its lease and allow a later successful retry.
    case.fixture.registry.dismiss(&case.id).unwrap();
    assert!(case.fixture.registry.discover().unwrap().is_empty());
}

#[test]
fn successful_sync_precedes_visibility_and_existing_marker_is_idempotent() {
    let case = Case::new("dismiss-order");
    let destination = case.dir().join(DISMISSED);
    let called = Cell::new(false);
    dismiss_with(&case.fixture.registry, &case.id, |file| {
        assert!(
            !destination.exists(),
            "only a private marker may exist during sync"
        );
        assert_eq!(file.metadata()?.len(), 0);
        called.set(true);
        file.sync_all()
    })
    .unwrap();
    assert!(called.get());
    assert!(destination.is_file());
    assert!(case.fixture.registry.discover().unwrap().is_empty());
    case.assert_originals();
    assert!(
        case.entries()
            .iter()
            .all(|name| !name.to_string_lossy().ends_with(".tmp"))
    );
    let before = fs::read(&destination).unwrap();
    dismiss_with(&case.fixture.registry, &case.id, |_| {
        panic!("already committed marker must not be reopened")
    })
    .unwrap();
    assert_eq!(fs::read(destination).unwrap(), before);
}

#[test]
fn temporary_open_collision_does_not_remove_or_replace_the_foreign_file() {
    let fixture = Fixture::new("dismiss-open-collision");
    let temporary = fixture.root.join("existing-temp");
    let destination = fixture.root.join(DISMISSED);
    fs::write(&temporary, b"pre-existing foreign bytes").unwrap();
    let error = publish_marker(&temporary, &destination, |_| {
        panic!("create_new must fail before sync")
    })
    .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read(&temporary).unwrap(), b"pre-existing foreign bytes");
    assert!(!destination.exists());
}

#[test]
fn destination_directory_collision_preserves_offer_and_unrelated_contents() {
    let case = Case::new("dismiss-publish-directory");
    let destination = case.dir().join(DISMISSED);
    fs::create_dir(&destination).unwrap();
    fs::write(destination.join("foreign"), b"retained directory contents").unwrap();
    let before = case.entries();
    let synced = Cell::new(false);
    let result = dismiss_with(&case.fixture.registry, &case.id, |file| {
        file.sync_all()?;
        synced.set(true);
        Ok(())
    });
    assert!(
        synced.get(),
        "publication failure happens after successful sync"
    );
    assert!(result.is_err());
    assert_eq!(
        fs::read(destination.join("foreign")).unwrap(),
        b"retained directory contents"
    );
    case.assert_offer_and_originals();
    assert_eq!(
        case.entries(),
        before,
        "publication failure cleans its temporary marker"
    );
}

#[test]
fn racing_final_file_is_never_replaced_after_sync() {
    let case = Case::new("dismiss-publish-race");
    let destination = case.dir().join(DISMISSED);
    let result = dismiss_with(&case.fixture.registry, &case.id, |file| {
        file.sync_all()?;
        // A foreign writer appears after the initial idempotency check. It is
        // outside the lease protocol, so publication must still refuse clobbering.
        fs::write(&destination, b"racing foreign marker bytes")
    });
    assert_eq!(result.unwrap_err().kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(
        fs::read(destination).unwrap(),
        b"racing foreign marker bytes"
    );
    case.assert_originals();
    assert!(
        case.entries()
            .iter()
            .all(|name| !name.to_string_lossy().ends_with(".tmp"))
    );
    // discover necessarily respects that foreign marker; this operation did not
    // publish it and makes no visibility claim against an external writer.
}

#[test]
fn sync_unwind_removes_its_private_marker_and_releases_the_lease() {
    let case = Case::new("dismiss-sync-unwind");
    let before = case.entries();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        dismiss_with(&case.fixture.registry, &case.id, |_| {
            std::panic::panic_any("owned marker sync panic")
        })
    }));
    assert_eq!(
        result.unwrap_err().downcast_ref::<&str>(),
        Some(&"owned marker sync panic")
    );
    case.assert_offer_and_originals();
    assert_eq!(case.entries(), before);
}

#[test]
fn active_lease_and_missing_session_fail_before_creating_any_marker() {
    let fixture = Fixture::new("dismiss-lease");
    let session = fixture.registry.begin(&fixture.output).unwrap();
    let dir = fixture.registry.root().join(session.id());
    let before = fixture::entries(&dir);
    let error = dismiss_with(&fixture.registry, session.id(), |_| {
        panic!("active source must fail before sync")
    })
    .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::WouldBlock);
    assert_eq!(fixture::entries(&dir), before);
    assert!(!dir.join(DISMISSED).exists());
    let missing = "deadbeef";
    let error = dismiss_with(&fixture.registry, missing, |_| {
        panic!("missing session must fail before sync")
    })
    .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::NotFound);
    assert!(!fixture.registry.root().join(missing).exists());
    drop(session);
}
