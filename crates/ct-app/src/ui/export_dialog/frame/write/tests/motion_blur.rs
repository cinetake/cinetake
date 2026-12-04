use super::*;

mod fixture {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/motion_blur_exports/fixture.rs"
    ));
}

#[test]
fn actual_png_writer_keeps_literal_motion_trails_and_nested_center_clock() {
    use fixture::{
        SIZE, color_project, content_group_project, expected, ms, nested_group_project, same,
    };
    for (project, at, shift, rgb) in [
        (color_project(), ms(1000), 0, [28, 0, 0]),
        // Content sampling of a static group's moving child.
        (content_group_project(true), ms(1000), 0, [28, 0, 0]),
        (content_group_project(true), ms(1100), 12, [28, 0, 0]),
        (nested_group_project(), ms(2250), 0, [28, 0, 0]),
        (nested_group_project(), ms(2300), 12, [0, 0, 28]),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("motion.png");
        let before = project.clone();
        let task = || FrameTask {
            project: project.clone(),
            project_path: None,
            time: at,
            size: SIZE,
            path: path.clone(),
        };
        task().write(&AtomicBool::new(false)).unwrap();
        let image = image::open(&path).unwrap().into_rgba8();
        assert_eq!(image.dimensions(), (SIZE[0], SIZE[1]));
        same(
            image.as_raw(),
            &expected(shift, rgb),
            "actual PNG publish/readback literal exposure",
        );
        let protected = std::fs::read(&path).unwrap();
        assert!(task().write(&AtomicBool::new(false)).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), protected);
        assert_eq!(
            std::fs::read_dir(directory.path()).unwrap().count(),
            1,
            "no leaked PNG staging"
        );
        assert_eq!(project, before);
    }
}
