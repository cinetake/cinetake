//! Generated transform and content exposure through real preview/export publishers.
#[path = "motion_blur_exports/delivery.rs"]
mod delivery;
#[path = "motion_blur_exports/fixture.rs"]
mod fixture;
#[path = "motion_blur_exports/native.rs"]
mod native;

use ct_engine::composition::build_scene;
use ct_engine::export::{ExportJob, ExportKind, export, render_frame};
use ct_engine::scene_cache::SceneCache;
use ct_media::{Container, MuxOptions, RateControl, VideoDecoder};
use ct_model::{FrameRate, Project, Time};
use ct_render::{Compositor, GpuContext, RenderTarget};
use fixture::*;
use std::{path::Path, sync::atomic::AtomicBool};

fn lossless_job(path: &Path, range: (Time, Time), fps: u32) -> ExportJob {
    ExportJob {
        path: path.into(),
        range,
        size: SIZE,
        frame_rate: FrameRate::new(fps, 1),
        chapters: false,
        captions: Default::default(),
        fit: Default::default(),
        mux: MuxOptions {
            container: Container::Matroska,
            fast_start: false,
        },
        kind: ExportKind::Video {
            encoder: "libx264rgb".into(),
            rate: RateControl::Quality(0),
            preset: Some("ultrafast".into()),
            keyframe_interval: None,
            audio: None,
            passes: Default::default(),
            software_fallback: None,
        },
        mark_synthetic: true,
    }
}

fn preview(project: &Project, time: Time, gpu: &GpuContext) -> Vec<u8> {
    let scene = build_scene(project, time, 1.0, &mut SceneCache::new(), |_| None);
    let target = RenderTarget::new(&gpu.device, SIZE);
    Compositor::new(&gpu.device, &gpu.queue).render(&scene, &target);
    target.read_rgba(&gpu.device, &gpu.queue)
}

fn decoded(path: &Path) -> Vec<ct_media::VideoFrame> {
    let mut decoder = VideoDecoder::open(path, None).unwrap();
    let mut frames = Vec::new();
    while let Some(frame) = decoder.next_frame().unwrap() {
        assert_eq!([frame.width, frame.height], SIZE);
        frames.push(frame);
    }
    frames
}

fn exact_routes(project: Project, range: (Time, Time), fps: u32, references: Vec<Vec<u8>>) {
    let before = project.clone();
    let directory = tempfile::tempdir().unwrap();
    let gpu = ct_render::headless_device().unwrap();
    let job = lossless_job(&directory.path().join("blur.mkv"), range, fps);
    fn clear_blur(timeline: &mut ct_model::Timeline) {
        for clip in timeline
            .tracks
            .iter_mut()
            .flat_map(|track| &mut track.clips)
        {
            clip.effects.motion_blur = None;
            if let ct_model::ClipSource::Group(group) = &mut clip.source {
                clear_blur(&mut group.timeline);
            }
        }
    }
    let mut plain = project.clone();
    clear_blur(&mut plain.timeline);
    let mut center_control = [0, 0, 0, 255].repeat((SIZE[0] * SIZE[1]) as usize);
    for y in 34..38 {
        for x in 68..76 {
            center_control[(y * 144 + x) * 4] = 252;
        }
    }
    same(
        &preview(&plain, range.0, &gpu),
        &center_control,
        "positive unblurred center geometry prerequisite",
    );
    for (index, expected) in references.iter().enumerate() {
        let at = range.0 + job.frame_rate.time_of_frame(index as i64);
        same(
            &preview(&project, at, &gpu),
            expected,
            "shared preview scene literal occupancy",
        );
        same(
            &render_frame(&project, at, SIZE, Some(&gpu)).unwrap(),
            expected,
            "offline frame literal occupancy",
        );
    }
    export(&project, &job, Some(&gpu), &AtomicBool::new(false), |_| {}).unwrap();
    let frames = decoded(&job.path);
    assert_eq!(frames.len(), references.len());
    for (index, (frame, expected)) in frames.iter().zip(&references).enumerate() {
        assert_eq!(frame.pts, job.frame_rate.time_of_frame(index as i64));
        same(&frame.rgba, expected, "lossless video literal occupancy");
    }

    let reference_path = directory.path().join("literal.gif");
    let mut reference =
        ct_media::GifWriter::create(&reference_path, SIZE[0], SIZE[1], job.frame_rate).unwrap();
    for pixels in &references {
        reference.write_frame(pixels).unwrap();
    }
    reference.finish().unwrap();
    let mut gif = job;
    gif.path = directory.path().join("blur.gif");
    gif.kind = ExportKind::Gif;
    gif.mux.container = Container::Gif;
    export(&project, &gif, Some(&gpu), &AtomicBool::new(false), |_| {}).unwrap();
    let frames = decoded(&gif.path);
    let literal = decoded(&reference_path);
    assert_eq!(frames.len(), references.len());
    assert_eq!(literal.len(), references.len());
    for (actual, expected) in frames.iter().zip(literal) {
        assert_eq!(actual.pts, expected.pts);
        same(
            &actual.rgba,
            &expected.rgba,
            "GIF of independently authored literal frames",
        );
    }
    assert_eq!(
        project, before,
        "all export routes preserve the source model"
    );
    directory.close().unwrap();
}

#[test]
fn color_exposure_uses_literal_equal_weight_occupancy_at_nonzero_export_range() {
    exact_routes(
        color_project(),
        (ms(1000), ms(1200)),
        10,
        vec![expected(0, [28, 0, 0]), expected(12, [28, 0, 0])],
    );
}

#[test]
fn retimed_nested_group_holds_center_picture_and_uses_its_local_transform_clock() {
    exact_routes(
        nested_group_project(),
        (ms(2250), ms(2350)),
        20,
        vec![expected(0, [28, 0, 0]), expected(12, [0, 0, 28])],
    );
}

#[test]
fn content_exposure_of_group_interior_motion_matches_across_preview_and_exports() {
    // Prerequisite: transform sampling of the static group stays sharp, so every
    // trail below comes from re-evaluating the group's animated content.
    let gpu = ct_render::headless_device().unwrap();
    let transform_only = content_group_project(false);
    let mut plain = transform_only.clone();
    plain.timeline.tracks[0].clips[0].effects.motion_blur = None;
    same(
        &preview(&transform_only, ms(1000), &gpu),
        &preview(&plain, ms(1000), &gpu),
        "transform sampling ignores interior motion",
    );
    exact_routes(
        content_group_project(true),
        (ms(1000), ms(1200)),
        10,
        vec![expected(0, [28, 0, 0]), expected(12, [28, 0, 0])],
    );
}
