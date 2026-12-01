// Test-only directory ownership shared by generated-media acceptance fixtures.
use std::io::Write;
use std::path::Path;

pub struct FailureArtifacts {
    directory: Option<tempfile::TempDir>,
}

impl FailureArtifacts {
    pub fn new(prefix: &str) -> Self {
        Self::from_directory(tempfile::Builder::new().prefix(prefix).tempdir().unwrap())
    }

    pub fn from_directory(directory: tempfile::TempDir) -> Self {
        Self {
            directory: Some(directory),
        }
    }

    pub fn path(&self) -> &Path {
        self.directory.as_ref().unwrap().path()
    }

    pub fn close(mut self) -> std::io::Result<()> {
        self.directory.take().unwrap().close()
    }
}

impl Drop for FailureArtifacts {
    fn drop(&mut self) {
        let Some(directory) = self.directory.take() else {
            return;
        };
        if std::thread::panicking() {
            let retained = directory.keep();
            // A diagnostic failure must not replace the original test panic.
            let _ = writeln!(
                std::io::stderr(),
                "RETAINED_GENERATED_TEST_ARTIFACTS={}",
                retained.display()
            );
        }
    }
}
