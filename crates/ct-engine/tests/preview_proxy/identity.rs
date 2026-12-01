use super::fixture::{Fixture, wait};
use ct_engine::MediaPlayer;
use ct_engine::preview_sources::{PreviewProxy, PreviewSourceError, PreviewSources};
use std::sync::Arc;

#[test]
fn duplicate_and_mismatched_original_bindings_are_rejected_without_player_changes() {
    let fixture = Fixture::new();
    let (binding, index) = fixture.proxy(0);
    assert_eq!(
        PreviewSources::new(vec![binding.clone(), binding.clone()]).unwrap_err(),
        PreviewSourceError::DuplicateSource
    );
    let mut different = fixture.info.clone();
    different.duration += ct_model::Time::from_millis(1);
    let wrong = PreviewProxy::new(
        fixture.source.clone(),
        different,
        0,
        fixture.path("proxy-0.mkv"),
        index.clone(),
        Arc::new(()),
    )
    .unwrap();
    let mut player = MediaPlayer::open(&fixture.source, &fixture.info, None, || {});
    wait(|| {
        player.update();
        player.current_frame().is_some()
    });
    let before = player.current_frame().unwrap().1;
    assert_eq!(
        player.set_preview_source(Some(wrong)),
        Err(PreviewSourceError::MismatchedSource)
    );
    assert_eq!(player.current_frame().unwrap().1, before);
    assert_eq!(player.position(), ct_model::Time::ZERO);
    assert_eq!(
        PreviewProxy::new(
            fixture.source.clone(),
            fixture.info.clone(),
            2,
            fixture.path("proxy-0.mkv"),
            index,
            Arc::new(())
        )
        .unwrap_err(),
        PreviewSourceError::MismatchedIndex
    );
    assert!(player.take_preview_event().is_none());
}
