//! Hidden logic must keep servicing the approved local session without a take.
use super::*;

fn hidden_tick(fixture: &mut Fixture, minimized: bool) {
    let mut input = egui::RawInput::default();
    let viewport = input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap();
    viewport.minimized = Some(minimized);
    viewport.occluded = Some(!minimized);
    let mut frame = eframe::Frame::_new_kittest();
    let _ = fixture.ctx.run_logic(&input, |ctx| {
        assert_eq!(ctx.input(|i| i.viewport().visible()), Some(false));
        // The real App hook currently delegates to tick_hidden. Do not call
        // ordinary tick/pump: that would hide the missing logic-only servicing.
        eframe::App::logic(&mut fixture.app, ctx, &mut frame);
    });
}

#[test]
fn actual_pipe_nonrecording_hidden_inspect_and_disconnect_retire() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    fixture.connect();
    assert!(fixture.app.recording.is_none());
    assert!(fixture.app.automation.view().recording_state.is_none());
    let original = fixture.app.root_project().clone();
    let path = fixture.app.doc.path.clone();
    let instance = fixture.app.doc.instance_id();
    let epoch = fixture.app.doc.editor.identity_epoch();
    let revision = fixture.app.doc.editor.revision();
    let history = fixture.app.doc.editor.undo_id();
    let directions = (
        fixture.app.doc.editor.can_undo(),
        fixture.app.doc.editor.can_redo(),
    );
    let selection = fixture.app.state.selection.clone();
    let settings = serde_json::to_value(&fixture.app.settings).unwrap();
    let reference = fixture
        .app
        .automation
        .session
        .as_ref()
        .unwrap()
        .document_ref(&fixture.app);

    for (sequence, minimized) in [(1, true), (2, false)] {
        fixture.submit(request(
            sequence,
            None,
            Command::Inspect {
                clip_offset: U64(0),
                marker_offset: U64(0),
                limit: 64,
            },
        ));
        let deadline = Instant::now() + Duration::from_secs(5);
        let reply = loop {
            hidden_tick(&mut fixture, minimized);
            match fixture.wire.as_ref().unwrap().replies.try_recv() {
                Ok(reply) => break reply.expect("authenticated hidden exchange"),
                Err(mpsc::TryRecvError::Disconnected) => {
                    panic!("hidden session unexpectedly disconnected")
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
            assert!(
                Instant::now() < deadline,
                "hidden non-recording session must dispatch Inspect"
            );
            thread::sleep(Duration::from_millis(2));
        };
        assert_eq!(reply.sequence, U64(sequence));
        let Outcome::Inspection(info) = reply.result.unwrap() else {
            panic!("hidden Inspect must return inspection");
        };
        assert_eq!(info.document, reference);
        assert_eq!(info.clip_count, U64(1));
        assert_eq!(info.clips[0].id, U64(fixture.clip.0));
        assert!(fixture.app.automation.view().enabled);
        assert!(fixture.app.automation.view().connected);
        assert!(fixture.app.recording.is_none());
        assert!(fixture.app.automation.view().recording_state.is_none());
    }

    // Drop the actual authenticated client, without Disable or an ordinary tick.
    // Only the hidden App hook may observe and retire this disconnected session.
    let wire = fixture.wire.as_mut().unwrap();
    wire.stop.store(true, Ordering::Release);
    wire.requests = None;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        hidden_tick(&mut fixture, true);
        let view = fixture.app.automation.view();
        let worker_finished = fixture
            .wire
            .as_ref()
            .unwrap()
            .worker
            .as_ref()
            .unwrap()
            .is_finished();
        if !view.enabled && !view.retiring && worker_finished {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "hidden disconnect must revoke and retire without a recording owner"
        );
        thread::sleep(Duration::from_millis(2));
    }
    fixture
        .wire
        .as_mut()
        .unwrap()
        .worker
        .take()
        .unwrap()
        .join()
        .unwrap();
    assert!(fixture.app.automation.credential_secret().is_none());
    assert!(fixture.app.automation.view().endpoint.is_none());
    assert!(fixture.app.automation.session.is_none());
    assert!(fixture.app.recording.is_none());
    assert_eq!(fixture.app.root_project(), &original);
    assert_eq!(fixture.app.doc.path, path);
    assert_eq!(fixture.app.doc.instance_id(), instance);
    assert_eq!(fixture.app.doc.editor.identity_epoch(), epoch);
    assert_eq!(fixture.app.doc.editor.revision(), revision);
    assert_eq!(fixture.app.doc.editor.undo_id(), history);
    assert_eq!(
        (
            fixture.app.doc.editor.can_undo(),
            fixture.app.doc.editor.can_redo()
        ),
        directions
    );
    assert_eq!(fixture.app.state.selection, selection);
    assert_eq!(
        serde_json::to_value(&fixture.app.settings).unwrap(),
        settings
    );
    fixture.close();
}
