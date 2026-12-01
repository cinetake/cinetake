//! Opt-in Windows check: only generated windows, temporary files, and no audio.
use super::*;
use std::sync::mpsc;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

struct Window {
    handle: usize,
    stop: Option<mpsc::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Window {
    fn new(x: i32) -> Self {
        let (ready, receive) = mpsc::channel();
        let (stop, stopped) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            let title: Vec<u16> = "Generated recorder test\0".encode_utf16().collect();
            // SAFETY: creates only our own opaque STATIC window on its owning
            // message thread. SS_WHITERECT paints generated content, not desktop pixels.
            let hwnd = unsafe {
                CreateWindowExW(
                    WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                    class.as_ptr(),
                    title.as_ptr(),
                    WS_POPUP | WS_VISIBLE | 6,
                    x,
                    120,
                    320,
                    240,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                )
            };
            assert!(!hwnd.is_null());
            let _ = ready.send(hwnd as usize);
            let deadline = Instant::now() + Duration::from_secs(30);
            while matches!(stopped.try_recv(), Err(mpsc::TryRecvError::Empty))
                && Instant::now() < deadline
            {
                let mut message = MSG::default();
                // SAFETY: dispatches this test thread's window messages only.
                unsafe {
                    while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                        TranslateMessage(&message);
                        DispatchMessageW(&message);
                    }
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            // SAFETY: only this owning thread destroys the still-retained HWND.
            unsafe {
                DestroyWindow(hwnd);
            }
        });
        let handle = receive.recv_timeout(Duration::from_secs(3)).unwrap();
        Self {
            handle,
            stop: Some(stop),
            thread: Some(thread),
        }
    }

    fn affinity(&self) -> u32 {
        let mut affinity = u32::MAX;
        // SAFETY: the window worker retains our exact HWND until Drop.
        assert_ne!(
            unsafe { GetWindowDisplayAffinity(self.handle as HWND, &mut affinity) },
            0
        );
        affinity
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

// Deliver a native shortcut to this test thread's own registration window.
fn deliver_hotkey(key: HotKey) {
    unsafe extern "system" fn find(hwnd: HWND, param: isize) -> i32 {
        let mut class = [0; 64];
        let len = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
        if String::from_utf16_lossy(&class[..len as usize]) == "global_hotkey_app" {
            unsafe { *(param as *mut HWND) = hwnd };
            return 0;
        }
        1
    }
    let mut hwnd: HWND = std::ptr::null_mut();
    unsafe {
        EnumThreadWindows(
            windows_sys::Win32::System::Threading::GetCurrentThreadId(),
            Some(find),
            (&mut hwnd as *mut HWND) as isize,
        );
        assert!(!hwnd.is_null());
        SendMessageW(hwnd, WM_HOTKEY, key.id() as usize, 0);
    }
}

#[test]
fn minimized_stop_before_countdown_needs_no_ui_pass() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, settings(), None, None);
    ctx.run_ui(input(false), |ui| {
        begin(
            ui.ctx(),
            &mut app,
            recording_settings("unused.mkv".into()),
            true,
            false,
            || None,
            |_| Ok(()),
        )
        .unwrap();
    })
    .drop_without_applying_deltas();
    // Inject the registered ID without claiming the user's desktop shortcut.
    let stop = HotKey::new(None, global_hotkey::hotkey::Code::F10);
    app.recording.as_mut().unwrap().restore.hotkeys = Some(Hotkeys {
        manager: GlobalHotKeyManager::new().unwrap(),
        pause: None,
        stop: Some(stop),
        marker: None,
    });
    deliver_hotkey(stop);
    let mut raw = input(false);
    raw.viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap()
        .minimized = Some(true);
    let output = ctx.run_logic(&raw, |ctx| {
        <EditorApp as eframe::App>::logic(&mut app, ctx, &mut eframe::Frame::_new_kittest())
    });
    assert!(app.recording.is_none());
    assert!(
        output.viewport_commands[&egui::ViewportId::ROOT]
            .contains(&ViewportCommand::Minimized(false))
    );
}

#[test]
#[ignore = "opens two generated windows and captures only the generated source; no audio or keyboard logging"]
fn native_visibility_and_taskbar_close_preserve_a_playable_take() {
    let target = Window::new(100);
    let bar = Window::new(500);
    for (remote_visible, minimized, hotkeys) in [
        (false, false, false),
        (true, false, false),
        (true, true, false),
        (true, true, true),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let output_path = directory.path().join("generated.mkv");
        let ctx = Context::default();
        let mut app = EditorApp::new_without_playback(
            &ctx,
            if hotkeys {
                Settings::default()
            } else {
                settings()
            },
            None,
            None,
        );
        app.recording_checkpoint_dir = Some(directory.path().join("autosave"));
        app.window_handle = Some(bar.handle);
        let mut recording = recording_settings(output_path.clone());
        recording.source = CaptureSource::Window(target.handle);
        ctx.run_ui(input(false), |ui| {
            begin(
                ui.ctx(),
                &mut app,
                recording.clone(),
                false,
                remote_visible,
                || None,
                win::window_target::check,
            )
            .unwrap()
        })
        .drop_without_applying_deltas();
        assert_eq!(
            bar.affinity(),
            if remote_visible {
                WDA_NONE
            } else {
                WDA_EXCLUDEFROMCAPTURE
            }
        );
        let Phase::Countdown { starter, .. } = &mut app.recording.as_mut().unwrap().phase else {
            unreachable!()
        };
        *starter = Some(Box::new(|settings, _, _| {
            Recorder::start(settings).map(Box::new)
        }));
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            ctx.run_ui(input(false), |ui| app.show(ui))
                .drop_without_applying_deltas();
            if let Some(Phase::Recording(recorder)) =
                app.recording.as_ref().map(|session| &session.phase)
                && recorder.elapsed() >= Time::from_millis(200)
            {
                if minimized && !hotkeys {
                    recorder.pause();
                }
                break;
            }
            assert!(Instant::now() < deadline, "native startup did not complete");
            assert!(
                app.recording.is_some(),
                "native startup failed: {:?}",
                app.state.notice.as_ref().map(|notice| &notice.text)
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        if minimized {
            let mut raw = input(!hotkeys);
            raw.viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .minimized = Some(true);
            let mut frame = eframe::Frame::_new_kittest();
            if hotkeys {
                let restore = &app.recording.as_ref().unwrap().restore;
                let (pause, marker, stop) = (
                    restore.pause_key().unwrap(),
                    restore.marker_key().unwrap(),
                    restore.stop_key().unwrap(),
                );
                for paused in [true, false] {
                    deliver_hotkey(pause);
                    let _ = ctx.run_logic(&raw, |ctx| {
                        <EditorApp as eframe::App>::logic(&mut app, ctx, &mut frame)
                    });
                    assert!(
                        matches!(&app.recording.as_ref().unwrap().phase, Phase::Recording(r) if r.is_paused() == paused)
                    );
                }
                deliver_hotkey(marker);
                deliver_hotkey(stop);
            }
            let closed = ctx.run_logic(&raw, |ctx| {
                <EditorApp as eframe::App>::logic(&mut app, ctx, &mut frame)
            });
            assert_eq!(
                closed
                    .viewport_commands
                    .get(&egui::ViewportId::ROOT)
                    .unwrap()
                    .contains(&ViewportCommand::CancelClose),
                !hotkeys
            );
            assert!(
                closed.viewport_commands[&egui::ViewportId::ROOT]
                    .contains(&ViewportCommand::Minimized(false))
            );
        } else {
            let closed = ctx.run_ui(input(true), |ui| app.show(ui));
            assert!(
                closed.viewport_output[&egui::ViewportId::ROOT]
                    .commands
                    .contains(&ViewportCommand::CancelClose)
            );
            closed.drop_without_applying_deltas();
        }
        assert!(
            matches!(app.recording.as_ref().map(|session| &session.phase), Some(Phase::Finishing(pending)) if pending.operation == finishing::Operation::Stop)
        );
        while app.recording.is_some() || app.root_project().timeline.all_clip_ids().is_empty() {
            assert!(Instant::now() < deadline, "Stop/import did not settle");
            // A repeated Close while finishing must keep the original Stop job.
            ctx.run_ui(input(app.recording.is_some()), |ui| app.show(ui))
                .drop_without_applying_deltas();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(bar.affinity(), WDA_NONE);
        assert_eq!(app.root_project().media.len(), 1);
        assert_eq!(app.root_project().timeline.all_clip_ids().len(), 1);
        assert!(app.doc.is_dirty());
        if hotkeys {
            assert_eq!(
                app.root_project().timeline.clips_recursive()[0]
                    .markers
                    .len(),
                1
            );
        }
        let probe = ct_media::probe(&output_path).unwrap();
        assert_eq!(probe.video.len(), 1);
        assert!(probe.audio.is_empty());
        assert!(probe.duration > Time::ZERO);
        let mut decoder = ct_media::VideoDecoder::open(&output_path, Some(0)).unwrap();
        assert!(decoder.next_frame().unwrap().is_some());
        drop(decoder);
        app.doc.editor.undo();
        assert!(app.root_project().timeline.all_clip_ids().is_empty());
        drop(app);
    }
}
