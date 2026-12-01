use super::*;
use std::thread::{self, ThreadId};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(3);

struct Resource {
    dropped: mpsc::Sender<ThreadId>,
}

impl Drop for Resource {
    fn drop(&mut self) {
        let _ = self.dropped.send(thread::current().id());
    }
}

fn resource() -> (Resource, mpsc::Receiver<ThreadId>) {
    let (dropped, received) = mpsc::channel();
    (Resource { dropped }, received)
}

fn receive<T>(rx: &mpsc::Receiver<T>) -> T {
    rx.recv_timeout(WAIT)
        .expect("owned test worker must settle")
}

#[test]
fn resource_moves_to_ui_only_after_one_explicit_take() {
    let (offer, mut owner) = channel();
    let (value, dropped) = resource();
    let (ready_tx, ready_rx) = mpsc::channel();
    let worker = thread::spawn(move || {
        owner.publish(value);
        ready_tx.send(()).unwrap();
        assert!(matches!(owner.wait(), Outcome::Accepted));
    });
    receive(&ready_rx);
    assert!(dropped.try_recv().is_err());
    let value = offer.take().expect("ready resource belongs to active UI");
    assert!(offer.take().is_none());
    offer.cancel();
    worker.join().unwrap();
    drop(offer);
    assert!(dropped.try_recv().is_err());
    drop(value);
    assert_eq!(receive(&dropped), thread::current().id());
    assert!(dropped.try_recv().is_err());
}

#[test]
fn cancellation_before_publication_remains_latched() {
    let (offer, mut owner) = channel();
    offer.cancel();
    offer.cancel();
    assert_eq!(owner.rejection(), Some(Rejection::Cancelled));
    let (value, dropped) = resource();
    let worker = thread::spawn(move || {
        let worker_id = thread::current().id();
        owner.publish(value);
        let Outcome::Rejected { value, reason } = owner.wait() else {
            panic!("cancelled start must never be adopted")
        };
        assert_eq!(reason, Rejection::Cancelled);
        drop(value);
        worker_id
    });
    assert!(offer.take().is_none());
    assert_eq!(receive(&dropped), worker.join().unwrap());
}

#[test]
fn cancellation_after_ready_prevents_late_adoption() {
    let (offer, mut owner) = channel();
    let (value, dropped) = resource();
    let (ready_tx, ready_rx) = mpsc::channel();
    let worker = thread::spawn(move || {
        owner.publish(value);
        ready_tx.send(()).unwrap();
        let Outcome::Rejected { value, reason } = owner.wait() else {
            panic!("cancelled ready resource must stay with worker")
        };
        assert_eq!(reason, Rejection::Cancelled);
        drop(value);
        thread::current().id()
    });
    receive(&ready_rx);
    offer.cancel();
    assert!(offer.take().is_none());
    assert_eq!(receive(&dropped), worker.join().unwrap());
    assert!(offer.take().is_none());
}

#[test]
fn owner_loss_after_ready_destroys_resource_on_the_worker() {
    let (offer, mut owner) = channel();
    let (value, dropped) = resource();
    let (ready_tx, ready_rx) = mpsc::channel();
    let worker = thread::spawn(move || {
        owner.publish(value);
        ready_tx.send(()).unwrap();
        let Outcome::Rejected { value, reason } = owner.wait() else {
            panic!("lost owner cannot accept")
        };
        assert_eq!(reason, Rejection::OwnerLost);
        drop(value);
        thread::current().id()
    });
    receive(&ready_rx);
    drop(offer);
    assert_eq!(receive(&dropped), worker.join().unwrap());
}

#[test]
fn owner_loss_while_opening_is_visible_before_and_after_ready() {
    let (offer, mut owner) = channel();
    let (value, dropped) = resource();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let worker = thread::spawn(move || {
        assert_eq!(owner.rejection(), None);
        entered_tx.send(()).unwrap();
        receive(&release_rx);
        assert_eq!(owner.rejection(), Some(Rejection::OwnerLost));
        owner.publish(value);
        let Outcome::Rejected { value, reason } = owner.wait() else {
            panic!("lost owner cannot accept")
        };
        assert_eq!(reason, Rejection::OwnerLost);
        drop(value);
        thread::current().id()
    });
    receive(&entered_rx);
    drop(offer);
    release_tx.send(()).unwrap();
    assert_eq!(receive(&dropped), worker.join().unwrap());
}

#[test]
fn explicit_cancel_stays_discard_when_the_ui_owner_is_later_lost() {
    let (offer, owner) = channel::<()>();
    offer.cancel();
    drop(offer);
    assert_eq!(owner.rejection(), Some(Rejection::Cancelled));
}

#[test]
fn worker_panic_after_ready_drains_slot_before_ui_can_be_last_owner() {
    let (offer, mut owner) = channel();
    let (value, dropped) = resource();
    let (ready_tx, ready_rx) = mpsc::channel();
    let (panic_tx, panic_rx) = mpsc::channel();
    let worker = thread::spawn(move || {
        let worker_id = thread::current().id();
        let result = std::panic::catch_unwind(move || {
            owner.publish(value);
            ready_tx.send(()).unwrap();
            receive(&panic_rx);
            panic!("generated panic after publishing ready");
        });
        assert!(result.is_err());
        worker_id
    });
    receive(&ready_rx);
    panic_tx.send(()).unwrap();
    let worker_id = worker.join().unwrap();
    assert_eq!(receive(&dropped), worker_id);
    assert!(offer.take().is_none());
    drop(offer);
    assert!(dropped.try_recv().is_err());
}

#[test]
fn emergency_worker_drop_destroys_value_outside_the_transition_lock() {
    struct Reentrant {
        shared: std::sync::Weak<Mutex<Slot<Reentrant>>>,
        dropped: mpsc::Sender<(ThreadId, bool)>,
    }
    impl Drop for Reentrant {
        fn drop(&mut self) {
            let shared = self.shared.upgrade().unwrap();
            let unlocked = shared.try_lock().is_ok();
            let _ = self.dropped.send((thread::current().id(), unlocked));
        }
    }
    let (offer, mut owner) = channel();
    let (dropped_tx, dropped_rx) = mpsc::channel();
    let value = Reentrant {
        shared: Arc::downgrade(&offer.shared),
        dropped: dropped_tx,
    };
    let worker = thread::spawn(move || {
        owner.publish(value);
        drop(owner);
        thread::current().id()
    });
    let (dropped_on, unlocked) = receive(&dropped_rx);
    assert_eq!(dropped_on, worker.join().unwrap());
    assert!(unlocked, "resource cleanup must never hold the slot mutex");
    assert!(offer.take().is_none());
}

#[test]
fn losing_one_request_cannot_change_another_requests_ready_value() {
    let (old_offer, old_owner) = channel::<()>();
    let (new_offer, mut new_owner) = channel::<()>();
    old_offer.cancel();
    drop(old_offer);
    assert_eq!(old_owner.rejection(), Some(Rejection::Cancelled));
    new_owner.publish(());
    assert_eq!(new_owner.rejection(), None);
    assert_eq!(new_offer.take(), Some(()));
    assert!(matches!(new_owner.wait(), Outcome::Accepted));
}
