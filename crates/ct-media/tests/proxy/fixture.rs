use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

pub struct Fixture {
    directory: PathBuf,
}

impl Fixture {
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let parent = Path::new(env!("CARGO_TARGET_TMPDIR"));
        std::fs::create_dir_all(parent).unwrap();
        for _ in 0..100 {
            let directory = parent.join(format!(
                "indexed-proxy-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match std::fs::create_dir(&directory) {
                Ok(()) => return Self { directory },
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("owned proxy fixture: {error}"),
            }
        }
        panic!("cannot reserve fixture directory")
    }
    pub fn path(&self, file: &str) -> PathBuf {
        self.directory.join(file)
    }
    fn generate(&self, name: &str, arguments: &[&str]) -> PathBuf {
        let output = self.path(name);
        let result = Command::new(super::ffmpeg_tools::tool("ffmpeg"))
            .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-n"])
            .args(arguments)
            .arg(&output)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "generated fixture: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        output
    }
    pub fn vfr(&self) -> PathBuf {
        self.generate("vfr.mkv", &[
            "-f", "lavfi", "-i", "nullsrc=s=65x49:r=100,format=gbrp,geq=r='16+N*20':g='32+N*7':b='200-N*13'",
            "-frames:v", "9", "-vf", "settb=1/1000,setpts='250+if(eq(N,0),0,if(eq(N,1),31,if(eq(N,2),70,if(eq(N,3),180,if(eq(N,4),201,if(eq(N,5),630,if(eq(N,6),651,if(eq(N,7),1150,1183))))))))'",
            "-fps_mode", "passthrough", "-enc_time_base", "1/1000", "-c:v", "ffv1", "-g", "1", "-pix_fmt", "bgr0", "-avoid_negative_ts", "disabled",
        ])
    }
    pub fn rational(&self) -> PathBuf {
        self.generate(
            "rational.mp4",
            &[
                "-f",
                "lavfi",
                "-i",
                "testsrc2=s=96x64:r=30000/1001",
                "-frames:v",
                "12",
                "-c:v",
                "libx264",
                "-crf",
                "0",
                "-g",
                "12",
                "-bf",
                "3",
                "-pix_fmt",
                "yuv420p",
                "-video_track_timescale",
                "30000",
            ],
        )
    }
    pub fn multistream(&self) -> PathBuf {
        self.generate(
            "screen-audio-camera.mkv",
            &[
                "-f",
                "lavfi",
                "-i",
                "color=red:s=80x60:r=25:d=0.2",
                "-f",
                "lavfi",
                "-i",
                "anullsrc=r=48000:cl=stereo:d=0.2",
                "-f",
                "lavfi",
                "-i",
                "color=blue:s=1600x900:r=25:d=0.2",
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
                "-c:a",
                "pcm_f32le",
                "-shortest",
            ],
        )
    }
    pub fn alpha(&self) -> PathBuf {
        self.generate(
            "alpha.mkv",
            &[
                "-f",
                "lavfi",
                "-i",
                "color=red@0.5:s=64x48:r=25:d=0.2,format=rgba",
                "-c:v",
                "ffv1",
                "-g",
                "1",
                "-pix_fmt",
                "bgra",
            ],
        )
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // This directory was atomically created by this fixture and contains only
        // its generated inputs/outputs. All native decoders are dropped first.
        std::fs::remove_dir_all(&self.directory).expect("release owned generated proxy fixture");
    }
}
