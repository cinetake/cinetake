use super::fixture::*;
use ct_model::Time;

#[test]
fn portrait_picture_respects_the_height_limit_before_first_upload() {
    let fixture = Fixture::with_size([64, 1536]);
    let (ctx, mut preview) = fixture.open(1024);
    settle(&ctx, &mut preview, 43);
    let frame = preview.player().current_frame().unwrap().0;
    assert_eq!([frame.width, frame.height], [43, 1024]);
    assert_eq!(frame.pixel(10, 100), [32, 192, 64, 255]);
    assert_eq!(fixture.project.media[0].info.video[0].height, 1536);
    check_time(&preview, Time::ZERO);
    drop(preview);
    fixture.close();
}

#[test]
fn distinct_desired_sizes_under_one_cap_remain_idle_and_restore_the_latest_request() {
    let fixture = Fixture::new();
    let (ctx, mut preview) = fixture.open(1151);
    preview.request_size(1200, 1200);
    preview.player_mut().seek(Time::from_millis(500));
    settle(&ctx, &mut preview, 1151);
    let stable = serial(&preview);

    // The desired size changes from 1216 to 1408, but the decoder's effective
    // size remains 1151. Remember the new desired size without a video restart.
    preview.request_size(1400, 1400);
    for _ in 0..16 {
        step(&ctx, &mut preview, None);
        assert_eq!(serial(&preview), stable);
        check_time(&preview, Time::from_millis(500));
        std::thread::yield_now();
    }

    step(&ctx, &mut preview, Some(1536));
    settle(&ctx, &mut preview, 1408);
    check_time(&preview, Time::from_millis(500));
    assert_eq!(preview.player().current_frame().unwrap().0.width, 1408);
    assert_eq!(fixture.project.media[0].info.video[0].width, 1536);
    drop(preview);
    fixture.close();
}
