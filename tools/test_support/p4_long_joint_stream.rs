//! Generated P4 clock fixtures only. No user media, settings or device access.
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

#[path = "p4_stream_mux.rs"]
mod stream_mux;
use stream_mux::{mux, write_wav};

static SERIAL: AtomicU64 = AtomicU64::new(0);

pub fn pcm_a() -> Vec<i16> {
    let mut samples = vec![0; 1_440_000];
    samples[1_128_000..1_132_000].fill(-2_048);
    samples[1_160_000..1_164_000].fill(2_048);
    samples
}

pub fn pcm_b() -> Vec<i16> {
    let mut samples = vec![0; 1_440_000];
    samples[1_136_000..1_140_000].fill(4_096);
    samples[1_152_000..1_156_000].fill(-8_192);
    samples
}

pub struct Fixture {
    directory: PathBuf,
}

impl Fixture {
    pub fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
        let directory = std::env::temp_dir().join(format!(
            "ct-p4-long-joint-{}-{nonce}-{serial}",
            std::process::id()
        ));
        fs::create_dir(&directory).unwrap();
        // Own the directory before any generation assertion can unwind.
        let fixture = Self { directory };
        write_wav(&fixture.path("a.wav"), &pcm_a());
        write_wav(&fixture.path("b.wav"), &pcm_b());
        mux(
            fixture.directory(),
            &fixture.path("a.wav"),
            &fixture.path("b.wav"),
            "90",
        );
        fixture
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.directory.join(name)
    }

    pub fn source(&self) -> PathBuf {
        self.path("joint.mkv")
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let _ = writeln!(
                std::io::stderr(),
                "RETAINED_P4_LONG_JOINT_INPUTS={}",
                self.directory.display()
            );
        } else if let Err(error) = fs::remove_dir_all(&self.directory) {
            let _ = writeln!(
                std::io::stderr(),
                "RETAINED_P4_LONG_JOINT_CLEANUP_FAILURE={} {error}",
                self.directory.display()
            );
        }
    }
}
