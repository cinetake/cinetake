//! A UI fixture's process-global locale must not change under another parallel test.
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct OwnedChild(Child);

impl Drop for OwnedChild {
    fn drop(&mut self) {
        // Only the child created by this fixture is terminated and reaped.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Runs the current test once in its own process. The parent returns true and
/// the exact child returns false so it executes the unchanged fixture body.
pub(crate) fn run() -> bool {
    const CHILD: &str = "CT_ISOLATED_PALETTE_TEST";
    let thread = std::thread::current();
    let name = thread.name().expect("a named unit-test thread");
    if std::env::var(CHILD).as_deref() == Ok(name) {
        return false;
    }
    let stdout = tempfile::NamedTempFile::new().unwrap();
    let stderr = tempfile::NamedTempFile::new().unwrap();
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", name, "--nocapture", "--color", "never"])
        .env(CHILD, name)
        .stdin(Stdio::null())
        .stdout(stdout.as_file().try_clone().unwrap())
        .stderr(stderr.as_file().try_clone().unwrap());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = OwnedChild(command.spawn().unwrap());
    // Only a backstop against a hung child. Heavy fixtures (actual MCP render,
    // save and reopen) need well over a minute while the rest of the suite runs
    // in parallel, so a tight limit failed them without any defect.
    let deadline = Instant::now() + Duration::from_secs(600);
    let status = loop {
        if let Some(status) = child.0.try_wait().unwrap() {
            break Some(status);
        }
        if Instant::now() >= deadline {
            break None;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    drop(child);
    let output = std::fs::read_to_string(stdout.path()).unwrap();
    let errors = std::fs::read_to_string(stderr.path()).unwrap();
    assert!(
        status.is_some_and(|status| status.success())
            && output.contains(&format!("test {name} ... ok"))
            && output.contains("test result: ok. 1 passed; 0 failed; 0 ignored;"),
        "isolated test must run exactly once and pass: {name}, {status:?}\n{output}\n{errors}"
    );
    true
}
