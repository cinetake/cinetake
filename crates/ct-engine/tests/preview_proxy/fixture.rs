use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use super::PreviewProxy;
use ct_media::proxy::{Limits, ProxyIndex, generate};
use ct_model::MediaInfo;

pub struct Fixture {
    directory: PathBuf,
    pub source: PathBuf,
    pub info: MediaInfo,
}

impl Fixture {
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let parent = option_env!("CARGO_TARGET_TMPDIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        std::fs::create_dir_all(&parent).unwrap();
        let directory = (0..100)
            .find_map(|_| {
                let directory = parent.join(format!(
                    "engine-proxy-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
                match std::fs::create_dir(&directory) {
                    Ok(()) => Some(directory),
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => None,
                    Err(error) => panic!("fixture directory: {error}"),
                }
            })
            .unwrap();
        let source = directory.join("original.mkv");
        let result = Command::new(super::ffmpeg_tools::tool("ffmpeg"))
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-nostdin",
                "-n",
                "-f",
                "lavfi",
                "-i",
            ])
            .arg("nullsrc=s=1600x900:r=10:d=1.2,geq=lum='32+N*12':cb=128:cr=128")
            .args(["-f", "lavfi", "-i"])
            .arg("aevalsrc=0.2*sin(2*PI*431*t)|0.1*sin(2*PI*733*t):s=48000:d=1.2")
            .args(["-f", "lavfi", "-i"])
            .arg("nullsrc=s=1500x1000:r=10:d=1.2,geq=lum='80+N*8':cb=200:cr=90")
            .args([
                "-map",
                "0:v",
                "-map",
                "1:a",
                "-map",
                "2:v",
                "-c:v",
                "ffv1",
                "-g",
                "1",
                "-pix_fmt",
                "yuv444p",
                "-c:a",
                "pcm_f32le",
            ])
            .arg(&source)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "generated source: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        let info = ct_media::probe(&source).unwrap();
        assert_eq!(
            info.video.iter().map(|v| v.index).collect::<Vec<_>>(),
            [0, 2]
        );
        Self {
            directory,
            source,
            info,
        }
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.directory.join(name)
    }

    pub fn proxy(&self, stream: usize) -> (PreviewProxy, Arc<ProxyIndex>) {
        let path = self.path(&format!("proxy-{stream}.mkv"));
        let index = Arc::new(
            generate(
                &self.source,
                stream,
                &path,
                Limits {
                    max_frames: 100,
                    max_output_bytes: 64 * 1024 * 1024,
                },
                &|| false,
                |_| {},
            )
            .unwrap(),
        );
        let binding = self.binding(stream, path, index.clone(), Arc::new(()));
        (binding, index)
    }

    pub fn binding(
        &self,
        stream: usize,
        path: PathBuf,
        index: Arc<ProxyIndex>,
        lease: Arc<dyn Send + Sync>,
    ) -> PreviewProxy {
        PreviewProxy::new(
            self.source.clone(),
            self.info.clone(),
            stream,
            path,
            index,
            lease,
        )
        .unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // Only known files in this exclusively created directory are ours.
        for name in ["original.mkv", "proxy-0.mkv", "proxy-2.mkv"] {
            let path = self.path(name);
            if path.exists() {
                std::fs::remove_file(path).expect("release generated proxy media");
            }
        }
        std::fs::remove_dir(&self.directory).expect("empty owned proxy fixture");
    }
}

pub fn wait(mut ready: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(15);
    while !ready() {
        assert!(Instant::now() < until, "preview request did not settle");
        std::thread::yield_now();
    }
}
