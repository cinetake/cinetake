use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use super::ffmpeg_tools;

pub struct Fixture {
    dir: PathBuf,
    pub path: PathBuf,
}

impl Fixture {
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "ct-player-resize-{}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        std::fs::create_dir(&dir).unwrap();
        let out = Self {
            path: dir.join("generated-av.mkv"),
            dir,
        };
        let result = Command::new(ffmpeg_tools::tool("ffmpeg"))
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-n",
                "-f",
                "lavfi",
                "-i",
            ])
            .arg("nullsrc=s=160x80:r=10:d=3,geq=lum='32+N*5+X/8':cb=128:cr=128")
            .args(["-f", "lavfi", "-i"])
            .arg("aevalsrc=0.2*sin(2*PI*431*t)|0.1*sin(2*PI*733*t):s=48000:d=3")
            .args([
                "-map",
                "0:v:0",
                "-map",
                "1:a:0",
                "-c:v",
                "ffv1",
                "-pix_fmt",
                "yuv444p",
                "-c:a",
                "pcm_f32le",
            ])
            .arg(&out.path)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "generated fixture: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        out
    }

    pub fn cleanup(self) {
        std::fs::remove_file(&self.path).unwrap();
        std::fs::remove_dir(&self.dir).unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        let _ = std::fs::remove_dir(&self.dir);
    }
}
