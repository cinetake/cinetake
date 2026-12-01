//! Opt-in acceptance for a generated HWND only, never a display or Recorder.

#[cfg(windows)]
#[path = "owned_window_capture/capture_handshake.rs"]
mod capture_handshake;
#[path = "owned_window_capture/coverage.rs"]
mod coverage;
#[cfg(windows)]
#[path = "owned_window_capture/encoded_reference.rs"]
mod encoded_reference;
#[path = "owned_window_capture/oracle.rs"]
mod oracle;
#[cfg(windows)]
#[path = "owned_window_capture/owned_output.rs"]
mod owned_output;
#[cfg(windows)]
#[path = "owned_window_capture/owned_window.rs"]
mod owned_window;

#[cfg(windows)]
#[test]
#[ignore = "creates and captures only its generated window; requires the private Job watchdog"]
fn captures_only_the_owned_generated_window() -> Result<(), String> {
    let destination = owned_output::Directory::from_runner()?;
    // Declare the window first: every capture error drops the grabber before HWND.
    let window = owned_window::OwnedWindow::open()?;
    let frames = capture_handshake::collect(&window)?;
    window.close()?;
    // No encoder or output file exists until all native buffers were recognized
    // in full and native capture/window teardown completed.
    let output = destination.reserve()?;
    encoded_reference::round_trip(output.path(), &frames)?;
    output.remove()?;
    destination.assert_empty()?;
    println!(
        "PASS: four owned 320x240 patterns; exact RGBA and raw/decoded 4-fps PTS; output removed"
    );
    Ok(())
}

#[cfg(windows)]
#[test]
#[ignore = "captures its generated target behind its own cover; requires the private Job watchdog"]
fn captures_owned_window_through_owned_occluder() -> Result<(), String> {
    let destination = owned_output::Directory::from_runner()?;
    if std::env::var("CT_OWNED_WINDOW_OCCLUDED").as_deref() != Ok("1") {
        return Err(
            "controlled occlusion requires the runner's explicit -Occluded selection".into(),
        );
    }
    let window = owned_window::OwnedWindow::open()?;
    let cover = owned_window::OwnedCover::open(&window)?;
    let frames = capture_handshake::collect_occluded(&cover)?;
    cover.close()?;
    window.close()?;
    // Only complete target patterns from behind the retained cover may reach
    // the encoder. Both native windows and capture are already stopped here.
    let output = destination.reserve()?;
    encoded_reference::round_trip(output.path(), &frames)?;
    output.remove()?;
    destination.assert_empty()?;
    println!(
        "PASS: four owned 320x240 patterns while fully covered; exact RGBA and raw/decoded 4-fps PTS; output removed"
    );
    Ok(())
}
