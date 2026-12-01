//! Only the generated child process owns the outstanding checkpoint on return.
use super::*;
use std::io::Read;
use std::process::{Command, Stdio};

#[test]
fn abrupt_writer_exit_releases_its_durable_checkpoint_to_another_process() {
    const CHILD_ROOT: &str = "CT_E14_TEST_CHECKPOINT_OWNER_CHILD_ROOT";
    if let Some(root) = std::env::var_os(CHILD_ROOT) {
        let root = PathBuf::from(root);
        let source = root.join("generated-legacy.ctproj");
        let mut owner = Document::from_recovery(&source).unwrap();
        owner
            .editor
            .apply("Child edit", |p| {
                p.settings.background[0] = 97;
                Ok::<_, ()>(())
            })
            .unwrap();
        owner.checkpoint_recovery_in(&root).unwrap();
        std::fs::write(root.join("owner-ready"), b"published").unwrap();
        // Parent closes its private pipe. exit() deliberately skips Document Drop;
        // this is a crash-lifetime check, without introducing a real UI process.
        std::io::stdin().read_exact(&mut [0]).unwrap_err();
        std::process::exit(0);
    }

    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("generated-legacy.ctproj");
    let mut original = Project::default();
    original.settings.background[0] = 19;
    original.save(&source).unwrap();
    let mut command = Command::new(std::env::current_exe().unwrap());
    command.args(["--exact", "document::recovery_owner_process::abrupt_writer_exit_releases_its_durable_checkpoint_to_another_process", "--nocapture"])
        .env(CHILD_ROOT, dir.path())
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = command.spawn().unwrap();
    let ready = dir.path().join("owner-ready");
    let deadline = Instant::now() + Duration::from_secs(45);
    while !ready.is_file() && Instant::now() < deadline && child.try_wait().unwrap().is_none() {
        std::thread::sleep(Duration::from_millis(10));
    }

    // Observe while the child owns the checkpoint. Release the pipe and reap the child
    // before asserting, so even the intentionally failing baseline cleans up its process.
    let claimed_while_live = ready.is_file() && Document::from_recovery(&source).is_ok();
    drop(child.stdin.take());
    let result = child.wait_with_output().unwrap();
    assert!(
        result.status.success() && ready.is_file(),
        "child writer must publish and exit without destructors: {:?}\n{}\n{}",
        result.status,
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(
        !claimed_while_live,
        "a separate process cannot adopt the living writer's checkpoint"
    );
    let mut expected = original;
    expected.settings.background[0] = 97;
    let mut recovered = Document::from_recovery(&source).unwrap();
    assert_eq!(
        recovered.root_project(),
        &expected,
        "last durable child edit must survive its abrupt exit"
    );
    assert!(recovered.is_dirty() && recovered.path.is_none());
    recovered.discard_autosave();
    assert!(!source.exists());
    drop(recovered);
    dir.close().unwrap();
}
