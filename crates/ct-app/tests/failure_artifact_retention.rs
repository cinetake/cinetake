//! Focused test-harness lifecycle checks; no media decoding, GPU or devices.
#[path = "../../../tools/test_support/failure_artifacts.rs"]
mod failure_artifacts;

use failure_artifacts::FailureArtifacts;
use std::{
    fs,
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

struct OwnedChild(Child);

impl Drop for OwnedChild {
    fn drop(&mut self) {
        // Terminate and reap only the process created by this test.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

const FAILURE: &str = "intentional generated-artifact assertion failure";
const INPUT: &[u8] = b"owned generated input";
const OUTPUT: &[u8] = &[0, 11, 128, 255];

fn owned(parent: &Path, prefix: &str) -> FailureArtifacts {
    let directory = tempfile::Builder::new()
        .prefix(prefix)
        .tempdir_in(parent)
        .unwrap();
    assert_eq!(directory.path().parent(), Some(parent));
    FailureArtifacts::from_directory(directory)
}

#[test]
fn successful_drop_removes_generated_directory() {
    let directory = FailureArtifacts::new("cinetake-retention-success-");
    let path = directory.path().to_path_buf();
    fs::write(path.join("generated.bin"), INPUT).unwrap();
    drop(directory);
    assert!(!path.exists(), "normal scope exit still cleans up");
}

#[test]
fn explicit_close_keeps_its_existing_cleanup_contract() {
    let directory = FailureArtifacts::new("cinetake-retention-close-");
    let path = directory.path().to_path_buf();
    fs::write(path.join("generated.bin"), INPUT).unwrap();
    directory.close().unwrap();
    assert!(!path.exists());
}

#[test]
fn unwinding_retains_exact_owned_bytes_and_original_panic() {
    let parent = tempfile::tempdir().unwrap();
    let directory = owned(parent.path(), "single-");
    let path = directory.path().to_path_buf();
    let result = std::panic::catch_unwind(move || {
        let artifacts = directory;
        fs::write(artifacts.path().join("generated.bin"), INPUT).unwrap();
        std::panic::panic_any(FAILURE.to_owned());
    });
    let panic = result.unwrap_err();
    assert_eq!(panic.downcast_ref::<String>().unwrap(), FAILURE);
    assert!(path.is_dir(), "unwind must preserve generated evidence");
    assert_eq!(fs::read(path.join("generated.bin")).unwrap(), INPUT);
    assert_eq!(fs::read_dir(&path).unwrap().count(), 1);
    parent.close().unwrap();
    assert!(!path.exists());
}

#[test]
fn unwinding_retains_both_source_and_output_owners() {
    let parent = tempfile::tempdir().unwrap();
    let input = owned(parent.path(), "source-");
    let output = owned(parent.path(), "output-");
    let input_path = input.path().to_path_buf();
    let output_path = output.path().to_path_buf();
    let result = std::panic::catch_unwind(move || {
        let owned_input = input;
        let owned_output = output;
        fs::write(owned_input.path().join("generated-input.bin"), INPUT).unwrap();
        fs::write(owned_output.path().join("generated-output.rgba"), OUTPUT).unwrap();
        std::panic::panic_any(FAILURE.to_owned());
    });
    assert_eq!(
        result.unwrap_err().downcast_ref::<String>().unwrap(),
        FAILURE
    );
    assert!(input_path.is_dir(), "source owner survives unwind");
    assert!(output_path.is_dir(), "output owner survives unwind");
    assert_eq!(
        fs::read(input_path.join("generated-input.bin")).unwrap(),
        INPUT
    );
    assert_eq!(
        fs::read(output_path.join("generated-output.rgba")).unwrap(),
        OUTPUT
    );
    parent.close().unwrap();
    assert!(!input_path.exists());
    assert!(!output_path.exists());
}

#[test]
fn a_directory_closed_before_later_panic_is_not_resurrected() {
    let parent = tempfile::tempdir().unwrap();
    let directory = owned(parent.path(), "already-closed-");
    let path = directory.path().to_path_buf();
    let result = std::panic::catch_unwind(move || {
        fs::write(directory.path().join("generated.bin"), INPUT).unwrap();
        directory.close().unwrap();
        std::panic::panic_any(FAILURE.to_owned());
    });
    assert_eq!(
        result.unwrap_err().downcast_ref::<String>().unwrap(),
        FAILURE
    );
    assert!(!path.exists());
    parent.close().unwrap();
}

#[test]
fn failed_test_process_reports_both_retained_directories_and_original_failure() {
    let parent = tempfile::tempdir().unwrap();
    let stdout = tempfile::NamedTempFile::new().unwrap();
    let stderr = tempfile::NamedTempFile::new().unwrap();
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args([
            "--exact",
            "forced_failure_child",
            "--ignored",
            "--nocapture",
        ])
        .env("CT_RETENTION_TEST_PARENT", parent.path())
        .stdin(Stdio::null())
        .stdout(stdout.as_file().try_clone().unwrap())
        .stderr(stderr.as_file().try_clone().unwrap());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = OwnedChild(command.spawn().unwrap());
    let deadline = Instant::now() + Duration::from_secs(60);
    let status = loop {
        if let Some(status) = child.0.try_wait().unwrap() {
            break Some(status);
        }
        if Instant::now() >= deadline {
            break None;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    // Release native process/file handles before inspecting or removing bytes.
    drop(child);
    let output = format!(
        "{}\n{}",
        fs::read_to_string(stdout.path()).unwrap(),
        fs::read_to_string(stderr.path()).unwrap()
    );
    assert!(
        status.is_some_and(|status| !status.success()),
        "the actual child test must fail within its bounded wait: {status:?}\n{output}"
    );
    assert!(output.contains(FAILURE), "{output}");
    assert!(
        output.contains("test result: FAILED. 0 passed; 1 failed;"),
        "{output}"
    );
    let paths: [std::path::PathBuf; 2] =
        serde_json::from_slice(&fs::read(parent.path().join("owned-paths.json")).unwrap()).unwrap();
    for path in &paths {
        assert_eq!(path.parent(), Some(parent.path()));
        assert!(path.is_dir(), "failed child retains {}", path.display());
        assert!(
            output.contains(&format!(
                "RETAINED_GENERATED_TEST_ARTIFACTS={}",
                path.display()
            )),
            "retained path must be discoverable in child output: {output}"
        );
    }
    assert_eq!(
        output.matches("RETAINED_GENERATED_TEST_ARTIFACTS=").count(),
        2
    );
    assert_eq!(
        fs::read(paths[0].join("generated-input.bin")).unwrap(),
        INPUT
    );
    assert_eq!(
        fs::read(paths[1].join("generated-output.rgba")).unwrap(),
        OUTPUT
    );
    parent.close().unwrap();
    assert!(paths.iter().all(|path| !path.exists()));
}

#[test]
#[ignore = "Intentional failure invoked only by the owning subprocess lifecycle test"]
fn forced_failure_child() {
    let parent = std::path::PathBuf::from(
        std::env::var_os("CT_RETENTION_TEST_PARENT").expect("owned subprocess parent required"),
    );
    assert!(parent.is_absolute() && parent.is_dir());
    let input = owned(&parent, "child-source-");
    let output = owned(&parent, "child-output-");
    fs::write(input.path().join("generated-input.bin"), INPUT).unwrap();
    fs::write(output.path().join("generated-output.rgba"), OUTPUT).unwrap();
    fs::write(
        parent.join("owned-paths.json"),
        serde_json::to_vec(&[input.path(), output.path()]).unwrap(),
    )
    .unwrap();
    panic!("{FAILURE}");
}
