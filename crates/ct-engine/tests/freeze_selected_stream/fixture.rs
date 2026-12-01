use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use ct_model::effects::FreezeRegion;
use ct_model::{Clip, ClipId, ClipSource, MediaId, MediaInfo, MediaItem, Project, Time};

pub(crate) struct Fixture {
    dir: PathBuf,
    pub(crate) path: PathBuf,
}

impl Fixture {
    pub(crate) fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("freeze-selected-stream");
        std::fs::create_dir_all(&root).unwrap();
        let dir = root.join(format!(
            "{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&dir).unwrap();
        let out = Self {
            path: dir.join("two-videos.mkv"),
            dir,
        };
        let result = Command::new(super::super::ffmpeg_tools::tool("ffmpeg"))
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-n",
                "-f",
                "lavfi",
                "-i",
            ])
            .arg("nullsrc=s=96x64:r=10:d=1,geq=lum='180+N':cb=128:cr=128")
            .args(["-f", "lavfi", "-i"])
            .arg("nullsrc=s=80x40:r=10:d=1,geq=lum='32+N*12':cb=128:cr=128")
            .args([
                "-map", "0:v:0", "-map", "1:v:0", "-c:v", "ffv1", "-pix_fmt", "yuv444p",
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

    pub(crate) fn project(
        &self,
        first_rotation: i32,
        selected_rotation: i32,
        reverse: bool,
    ) -> (Project, ClipId) {
        let mut info = ct_media::probe(&self.path).unwrap();
        assert_eq!(info.video.len(), 2);
        assert_eq!((info.video[0].index, info.video[1].index), (0, 1));
        // The project stores authoritative interpretation metadata. This test uses
        // explicit rotations, not a claim about a muxer's display-matrix writer.
        info.video[0].rotation = first_rotation;
        info.video[1].rotation = selected_rotation;
        if reverse {
            info.video.reverse();
        }
        project(self.path.clone(), info, Some(1))
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        let _ = std::fs::remove_dir(&self.dir);
    }
}

pub(super) fn project(
    path: PathBuf,
    info: MediaInfo,
    selected: Option<usize>,
) -> (Project, ClipId) {
    let mut project = Project::default();
    project.settings.canvas = [200, 400];
    project.media.push(MediaItem {
        id: MediaId(1),
        path,
        name: "Generated two streams".into(),
        info,
        cursor: None,
        provenance: None,
    });
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(900),
        ClipSource::Media {
            media: MediaId(1),
            video_stream: selected,
            audio_stream: None,
        },
        Time::ZERO,
        Some(Time::from_seconds(1.0)),
    );
    clip.effects.freeze = Some(FreezeRegion {
        rect: [0.0, 0.0, 0.5, 0.25],
        frame: Time::from_millis(200),
        ..Default::default()
    });
    let id = project.timeline.insert_clip(0, clip).unwrap();
    project.timeline.validate().unwrap();
    (project, id)
}
