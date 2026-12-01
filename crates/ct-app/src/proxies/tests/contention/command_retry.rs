//! Existing app commands recover a pre-publication Reload failure.
//! Generated media only; no GPU, playback device, or settings file is opened.

use super::*;
use crate::{EditorApp, document::Document, ui::media_bin::commands::Command};
use std::io::Read;

mod support;
use support::{AppOwner, Snapshot, finish, settle, waveform};

#[test]
fn app_generate_command_recovers_same_reload_tickets_without_editing_history() {
    let mut fixture = Fixture::new();
    let mut alias = fixture.project.media[0].clone();
    alias.id = MediaId(2);
    fixture.project.media.push(alias);
    fixture.library.reset_for(&fixture.project);
    fixture.settle_library();
    let mut configured = Hold::configure(&mut fixture, false);
    configured.release();
    drop(configured);

    let ctx = fixture.ctx.clone();
    let mut owner = AppOwner(EditorApp::new_without_playback(
        &ctx,
        crate::app::tests::settings(),
        None,
        None,
    ));
    let app = &mut owner.0;
    app.doc = Document::new(fixture.project.clone(), None);
    std::mem::swap(&mut app.media, &mut fixture.library);
    // Keep both real Undo and Redo entries, rather than only an empty-history check.
    for name in ["History sentinel", "Redo sentinel"] {
        app.doc
            .editor
            .apply(name, |project| {
                project.media[0].name = name.into();
                Ok::<_, ()>(())
            })
            .unwrap();
    }
    assert!(app.doc.editor.undo());
    assert!(app.doc.editor.undo_id().is_some());
    assert!(app.doc.editor.redo_id().is_some());
    app.state.selected_media = Some(MediaId(2));
    app.state.playhead = ct_model::Time::from_millis(17);
    app.state.timeline.range = Some((
        ct_model::Time::from_millis(5),
        ct_model::Time::from_millis(35),
    ));
    let before = Snapshot::of(app);
    let project = app.root_project().clone();
    let source = project.media[0].path.clone();
    let source_bytes = std::fs::read(&source).unwrap();
    let cache = app.media.proxy_cache();
    let epoch = cache.proxy_epoch();
    let previous = [MediaId(1), MediaId(2)].map(|id| {
        let entry = app.media.get(id).unwrap();
        (entry.generation(), entry.thumbnail.as_ref().unwrap().id())
    });

    let mut external = std::fs::File::options()
        .read(true)
        .write(true)
        .open(
            fixture
                .directory
                .path()
                .join("controlled-cache/.ct-budget-v1"),
        )
        .unwrap();
    let mut magic = [0; 8];
    external.read_exact(&mut magic).unwrap();
    assert_eq!(&magic, b"CTBUDG01");
    external.try_lock().unwrap();
    assert!(cache.local_available());
    app.media.reload_path(&project, &source);
    settle(app, &ctx);
    let requests = [MediaId(1), MediaId(2)].map(|id| {
        let index = (id.0 - 1) as usize;
        let entry = app.media.get(id).unwrap();
        assert_ne!(entry.generation(), previous[index].0);
        assert!(!entry.thumbnail_pending);
        assert_ne!(entry.thumbnail.as_ref().unwrap().id(), previous[index].1);
        let request = app.media.proxy_request(app.doc.instance_id(), id).unwrap();
        assert!(request.refresh.is_some());
        request
    });
    let first_ticket = requests[0].refresh.as_ref().unwrap();
    // Fresh uncached work during failure must not be promoted into the later revision.
    assert_eq!(
        cache
            .waveform_with_ticket(&source, 0, 100, Some(first_ticket), || waveform(71))
            .unwrap()
            .peaks,
        vec![71; 100]
    );
    drop(external);

    assert_eq!(
        cache
            .waveform_with_ticket(&source, 0, 100, Some(first_ticket), || waveform(73))
            .unwrap()
            .peaks,
        vec![73; 100]
    );
    let assets =
        crate::media_cache::namespace_directory(&fixture.directory.path().join("controlled-cache"));
    assert!(
        !assets.exists() || std::fs::read_dir(assets).unwrap().next().is_none(),
        "ordinary cache work must not retry failed preparation"
    );

    assert!(Command::GenerateProxy.enabled(app));
    assert_eq!(Command::GenerateProxy.target(app), Some(MediaId(2)));
    Command::GenerateProxy.execute(app, &ctx);
    finish(app, &ctx);
    let outcome = app.proxies.status(MediaId(2));
    let first = app.proxies.proxy(MediaId(1), 0);
    let second = app.proxies.proxy(MediaId(2), 0);
    let shared = first.is_some() && first == second;
    if shared {
        assert!(app.proxies.enabled(MediaId(1)) && app.proxies.enabled(MediaId(2)));
        pictures::manager_proxy(&fixture, first.clone().unwrap());
        // Cache behavior proves that the captured library tickets are still current:
        // replacing one via refresh_ticket would invalidate the old ticket's writes.
        let fresh = cache
            .waveform_with_ticket(&source, 0, 100, Some(first_ticket), || waveform(79))
            .unwrap();
        assert_eq!(fresh.peaks, vec![79; 100]);
        for request in &requests {
            for ticket in [
                request.refresh.clone().unwrap(),
                app.media
                    .proxy_request(app.doc.instance_id(), request.media)
                    .unwrap()
                    .refresh
                    .unwrap(),
            ] {
                let stored = cache
                    .waveform_with_ticket(&source, 0, 100, Some(&ticket), || {
                        panic!(
                            "original and current alias tickets must share the recovered revision"
                        )
                    })
                    .unwrap();
                assert_eq!(stored.peaks, vec![79; 100]);
            }
            assert_eq!(
                app.media.get(request.media).unwrap().generation(),
                request.generation
            );
        }
        assert!(Command::UseOriginal.enabled(app));
        Command::UseOriginal.execute(app, &ctx);
        assert!(!app.proxies.enabled(MediaId(1)) && !app.proxies.enabled(MediaId(2)));
        assert!(app.proxies.proxy(MediaId(1), 0).is_none());
        assert!(app.proxies.proxy(MediaId(2), 0).is_none());
        assert!(Command::UseProxy.enabled(app));
        Command::UseProxy.execute(app, &ctx);
        assert_eq!(app.proxies.proxy(MediaId(1), 0), first);
        assert_eq!(app.proxies.proxy(MediaId(2), 0), second);
    }
    assert_eq!(Snapshot::of(app), before);
    assert_eq!(cache.proxy_epoch(), epoch);
    assert_eq!(std::fs::read(&source).unwrap(), source_bytes);
    drop(first);
    drop(second);
    drop(requests);
    drop(cache);
    drop(owner);
    fixture.close(Manager::default());
    assert!(
        matches!(
            outcome,
            Status::Ready {
                streams: 1,
                unsupported: 0
            }
        ),
        "the actual Generate command must recover after the external owner releases: {outcome:?}"
    );
    assert!(
        shared,
        "both exact-path aliases must share the recovered descriptor"
    );
}
