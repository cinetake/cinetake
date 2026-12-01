//! One actual Windows kernel witness, isolated entirely to owned test processes.
use super::*;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows_sys::Win32::System::Threading::{
    GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
};

const MODE: &str = "CT_P4_JOB_LIFECYCLE_MODE";
const DIRECTORY: &str = "CT_P4_JOB_LIFECYCLE_DIRECTORY";
struct TestChild(Child);
impl Drop for TestChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn spawn(name: &str, mode: &str, directory: &Path) -> TestChild {
    use std::os::windows::process::CommandExt;
    TestChild(
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", name, "--nocapture", "--color", "never"])
            .env(MODE, mode)
            .env(DIRECTORY, directory)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x08000000)
            .spawn()
            .unwrap(),
    )
}
fn until(mut predicate: impl FnMut() -> bool) {
    let start = Instant::now();
    while !predicate() {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "owned process did not reach the required state"
        );
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn kill_on_close_ends_assigned_child_after_owner_exits_without_rust_drop() {
    let name = thread::current().name().unwrap().to_owned();
    match std::env::var(MODE).as_deref() {
        Ok("child") => {
            let directory = std::env::var_os(DIRECTORY).unwrap();
            fs::write(Path::new(&directory).join("child-ready"), b"running").unwrap();
            // Never reaches normal completion within the parent's bounded check.
            thread::sleep(Duration::from_secs(60));
            panic!("test child escaped the owner's kill-on-close Job");
        }
        Ok("owner") => {
            let directory = std::env::var_os(DIRECTORY).unwrap();
            let directory = Path::new(&directory);
            let job = Job::new().unwrap();
            let mut child = spawn(&name, "child", directory);
            job.assign(&child.0).unwrap();
            until(|| directory.join("child-ready").exists());
            assert!(child.0.try_wait().unwrap().is_none());
            fs::write(directory.join("assigned-pid.tmp"), child.0.id().to_string()).unwrap();
            fs::rename(
                directory.join("assigned-pid.tmp"),
                directory.join("assigned-pid"),
            )
            .unwrap();
            until(|| directory.join("parent-has-handle").exists());
            // Deliberately skips Rust destructors. Windows closes the unnamed
            // Job handle with the process; the outer test retained child handle
            // must become signaled. It does not kill by PID or process name.
            std::process::exit(91);
        }
        _ => {}
    }
    let directory = tempfile::tempdir().unwrap();
    let mut owner = spawn(&name, "owner", directory.path());
    until(|| directory.path().join("assigned-pid").exists());
    assert!(owner.0.try_wait().unwrap().is_none());
    let pid: u32 = fs::read_to_string(directory.path().join("assigned-pid"))
        .unwrap()
        .parse()
        .unwrap();
    // SAFETY: The PID was emitted by this test's own process only after it
    // assigned its child and verified liveness. Owner is waiting for this ack.
    let raw = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | PROCESS_TERMINATE,
            0,
            pid,
        )
    };
    assert!(!raw.is_null());
    // SAFETY: This successful OpenProcess result is a new owned handle.
    let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
    let mut code = 0;
    // SAFETY: Valid owned process handle and live output pointer.
    assert_ne!(
        unsafe { GetExitCodeProcess(handle.as_raw_handle(), &mut code) },
        0
    );
    assert_eq!(code, 259, "assigned child must be live before owner exit");
    fs::write(directory.path().join("parent-has-handle"), b"ack").unwrap();
    let mut owner_status = None;
    until(|| {
        owner_status = owner.0.try_wait().unwrap();
        owner_status.is_some()
    });
    assert_eq!(owner_status.unwrap().code(), Some(91));
    // SAFETY: Wait observes this retained owned process handle, not a reusable PID.
    let waited = unsafe { WaitForSingleObject(handle.as_raw_handle(), 5000) };
    if waited == WAIT_TIMEOUT {
        // Counterprobe cleanup is explicit: the parent can terminate only this
        // known child handle before retaining the failed positive assertion.
        assert_ne!(unsafe { TerminateProcess(handle.as_raw_handle(), 92) }, 0);
        assert_eq!(
            unsafe { WaitForSingleObject(handle.as_raw_handle(), 5000) },
            WAIT_OBJECT_0
        );
    }
    assert_eq!(
        waited, WAIT_OBJECT_0,
        "Job must terminate assigned child when its owner exits"
    );
    assert_ne!(
        unsafe { GetExitCodeProcess(handle.as_raw_handle(), &mut code) },
        0
    );
    assert_ne!(code, 259);
}
