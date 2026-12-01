use ct_media::{MediaWriter, RateControl, VideoSettings, WriterOptions};
use ct_model::FrameRate;
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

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
                "profile-proxy-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match std::fs::create_dir(&directory) {
                Ok(()) => return Self { directory },
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("reserve owned proxy profile fixture: {error}"),
            }
        }
        panic!("cannot reserve proxy profile fixture directory")
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.directory.join(name)
    }

    pub fn video(&self, name: &str, size: [u32; 2], frames: &[Vec<u8>]) -> PathBuf {
        let path = self.path(name);
        let mut writer = MediaWriter::create_with_options(
            &path,
            Some(&VideoSettings {
                encoder: "ffv1".into(),
                width: size[0],
                height: size[1],
                frame_rate: FrameRate::new(25, 1),
                rate: RateControl::Quality(0),
                keyframe_interval: Some(1),
                preset: None,
            }),
            None,
            &[],
            None,
            &WriterOptions {
                preserve_alpha: true,
                ..Default::default()
            },
        )
        .unwrap();
        for frame in frames {
            writer.write_video(frame, size[0], size[1]).unwrap();
        }
        writer.finish().unwrap();
        path
    }

    pub fn vfr(&self) -> PathBuf {
        let output = self.path("vfr.mkv");
        let result = std::process::Command::new(super::ffmpeg_tools::tool("ffmpeg"))
            .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-n"])
            .args([
                "-f", "lavfi", "-i", "nullsrc=s=65x49:r=100,format=gbrp,geq=r='16+N*20':g='32+N*7':b='200-N*13'",
                "-frames:v", "9", "-vf", "settb=1/1000,setpts='250+if(eq(N,0),0,if(eq(N,1),31,if(eq(N,2),70,if(eq(N,3),180,if(eq(N,4),201,if(eq(N,5),630,if(eq(N,6),651,if(eq(N,7),1150,1183))))))))'",
                "-fps_mode", "passthrough", "-enc_time_base", "1/1000", "-c:v", "ffv1", "-g", "1", "-pix_fmt", "bgr0", "-avoid_negative_ts", "disabled",
            ])
            .arg(&output)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "generated VFR fixture: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        output
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // This directory was exclusively reserved above; native owners drop first.
        std::fs::remove_dir_all(&self.directory).expect("release owned proxy profile files");
    }
}
