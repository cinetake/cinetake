use super::*;
use ct_model::cursor::{CursorRecord, CursorWriter, MouseButton};
use ct_model::cursor_edit::{BuiltInCursor, CursorReplacement};

#[test]
fn camera_magnification_requests_sharp_original_cursor_and_click_artwork() {
    let (mut original, image) = effects::gradient_project();
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "camera-cursor-{}-{unique}.ctcursor",
        std::process::id()
    ));
    let mut writer =
        CursorWriter::new(std::fs::File::create(&path).unwrap(), SIZE[0], SIZE[1]).unwrap();
    writer
        .write(&CursorRecord::Move {
            t: Time::ZERO,
            x: 64.0,
            y: 48.0,
            image: 0,
            visible: true,
        })
        .unwrap();
    writer
        .write(&CursorRecord::Click {
            t: Time::ZERO,
            x: 64.0,
            y: 48.0,
            button: MouseButton::Left,
            down: true,
        })
        .unwrap();
    writer.flush().unwrap();
    drop(writer);
    original.media[0].cursor = Some(path.clone());
    let clip = &mut original.timeline.tracks[0].clips[0];
    clip.cursor.replacement = Some(CursorReplacement::BuiltIn(BuiltInCursor::Arrow));
    clip.cursor.clicks = Some(ct_model::cursor_effects::ClickRings {
        radius: 25.0,
        ..Default::default()
    });
    let mut project = with_camera(&original, camera_json([0.5, 0.5], 0.05), &[]);
    let mut cache = SceneCache::new();
    let scene = build_scene(&project, Time::from_seconds(0.1), 1.0, &mut cache, |_| {
        Some(image.clone())
    });
    let cursor = scene
        .layers
        .iter()
        .find_map(|layer| match &layer.content {
            LayerContent::Image(image) => Some(image),
            _ => None,
        })
        .expect("original cursor artwork");
    assert!(
        cursor.width >= 640,
        "32px original vector cursor needs 20x demand, got {}",
        cursor.width
    );
    let ring = scene
        .layers
        .iter()
        .filter_map(|layer| match &layer.content {
            LayerContent::PremultipliedImage(image) if image.key != 501 => Some((layer, image)),
            _ => None,
        })
        .next()
        .expect("click ring");
    assert!(
        ring.1.width as f32 >= ring.0.transform.a.abs().min(4096.0),
        "click artwork must honor its visible output diameter"
    );
    let gpu = headless_device().unwrap();
    let target = RenderTarget::new(&gpu.device, SIZE);
    let mut renderer = Compositor::new(&gpu.device, &gpu.queue);
    for index in 0..32 {
        project.timeline.camera.as_mut().unwrap().view.value.extent =
            1.0 - index as f32 / 31.0 * 0.95;
        let frame = build_scene(&project, Time::from_seconds(0.1), 1.0, &mut cache, |_| {
            Some(image.clone())
        });
        renderer.render(&frame, &target);
        let _ = target.read_rgba(&gpu.device, &gpu.queue);
        assert!(
            renderer.cached_textures() <= 16,
            "fixed raster buckets cannot create one GPU texture per camera frame"
        );
        assert!(
            renderer.retained_texture_bytes() < 20 * 1024 * 1024,
            "fixed cursor/click buckets remain bounded: {} bytes",
            renderer.retained_texture_bytes()
        );
    }
    drop(cache);
    std::fs::remove_file(path).unwrap();
}
