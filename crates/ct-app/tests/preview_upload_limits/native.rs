use super::fixture::*;
use ct_model::Time;

#[test]
fn first_picture_is_bounded_before_any_viewport_texture_exists() {
    let fixture = Fixture::new();
    let (ctx, mut preview) = fixture.open(1024);
    // No request_size or synthetic seek can make the initial image safe by accident.
    settle(&ctx, &mut preview, 1024);
    let frame = preview.player().current_frame().unwrap().0;
    assert_eq!([frame.width, frame.height], [1024, 43]);
    assert_eq!(frame.pixel(100, 20), [32, 192, 64, 255]);
    check_time(&preview, Time::ZERO);
    assert!(preview.matches(&fixture.project.media[0]));
    assert_eq!(fixture.project.media[0].info.video[0].width, 1536);
    drop(preview);
    fixture.close();
}

#[test]
fn shrinking_and_growing_cap_recovers_with_the_same_desired_viewport_and_clock() {
    let fixture = Fixture::new();
    let (ctx, mut preview) = fixture.open(2048);
    preview.request_size(1600, 1600);
    preview.player_mut().seek(Time::from_millis(500));
    settle(&ctx, &mut preview, 1536);
    step(&ctx, &mut preview, Some(1151));
    assert!(
        preview
            .texture()
            .is_none_or(|t| t.size().into_iter().all(|v| v <= 1151)),
        "already uploaded oversized image must be retired on cap shrink"
    );
    settle(&ctx, &mut preview, 1151);
    check_time(&preview, Time::from_millis(500));
    // Growing restores the stored viewport request; it must not remain at the cap.
    step(&ctx, &mut preview, Some(1536));
    settle(&ctx, &mut preview, 1536);
    check_time(&preview, Time::from_millis(500));
    let stable = serial(&preview);
    for _ in 0..8 {
        preview.request_size(1600, 1600);
        step(&ctx, &mut preview, Some(1536));
    }
    assert_eq!(
        serial(&preview),
        stable,
        "unchanged effective limit is a true no-op"
    );
    drop(preview);
    fixture.close();
}

#[test]
fn queued_native_picture_is_not_uploaded_under_a_smaller_announced_cap() {
    let fixture = Fixture::new();
    let (ctx, mut preview) = fixture.open(2048);
    // Deliver an actual native frame into MediaPlayer without Preview uploading it.
    wait(|| {
        assert!(preview.player_mut().update().is_empty());
        preview.player().current_frame().is_some()
    });
    assert_eq!(preview.player().current_frame().unwrap().0.width, 1536);
    assert!(preview.texture().is_none());
    step(&ctx, &mut preview, Some(1024));
    assert!(preview.texture().is_none_or(|t| t.size()[0] <= 1024));
    settle(&ctx, &mut preview, 1024);
    check_time(&preview, Time::ZERO);
    drop(preview);
    fixture.close();
}

#[test]
fn extreme_viewport_request_cannot_overflow_or_escape_the_cap() {
    let fixture = Fixture::new();
    let (ctx, mut preview) = fixture.open(2048);
    preview.request_size(u32::MAX, u32::MAX);
    settle(&ctx, &mut preview, 1536);
    let stable = serial(&preview);
    for _ in 0..8 {
        preview.request_size(u32::MAX - 1, u32::MAX);
        step(&ctx, &mut preview, None);
    }
    assert_eq!(
        serial(&preview),
        stable,
        "equivalent saturated requests must not restart decoding"
    );
    preview.request_size(0, 0);
    settle(&ctx, &mut preview, 1);
    check_time(&preview, Time::ZERO);
    drop(preview);
    fixture.close();
}

#[test]
fn ordinary_quantized_requests_and_original_export_keep_existing_behavior() {
    let fixture = Fixture::new();
    let original = serde_json::to_vec(&fixture.project).unwrap();
    let (ctx, mut preview) = fixture.open(2048);
    preview.request_size(900, 900);
    settle(&ctx, &mut preview, 960);
    let stable = serial(&preview);
    for request in [897, 928, 959, 960] {
        preview.request_size(request, request);
        for _ in 0..3 {
            step(&ctx, &mut preview, None);
        }
    }
    assert_eq!(serial(&preview), stable);
    let pixels =
        ct_engine::export::render_frame(&fixture.project, Time::ZERO, super::generated::SIZE, None)
            .unwrap();
    let pixel = |x: usize| &pixels[(32 * 1536 + x) * 4..(32 * 1536 + x) * 4 + 4];
    assert_eq!(pixel(1000), [0, 0, 0, 255]);
    assert_eq!(pixel(1001), [255, 255, 255, 255]);
    assert_eq!(serde_json::to_vec(&fixture.project).unwrap(), original);
    drop(preview);
    fixture.close();
}
