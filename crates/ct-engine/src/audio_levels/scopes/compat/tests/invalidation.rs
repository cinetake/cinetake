use super::*;

#[test]
fn root_binding_changes_invalidate_even_when_the_audio_mix_is_unchanged() {
    let old = project();
    for binding in [
        Binding::TrackPreMaster(old.timeline.tracks[0].id),
        Binding::Unbound,
    ] {
        let mut new = old.clone();
        root_annotation(&mut new).audio_source = binding;
        assert_both(&old, &new, false, "root binding");
    }
}

#[test]
fn every_visualizer_mode_and_local_declaration_identity_are_part_of_compatibility() {
    let old = project();
    for kind in [AnnotationKind::AudioWaveform, AnnotationKind::AudioSpectrum] {
        let mut new = old.clone();
        root_annotation(&mut new).kind = kind;
        assert_both(&old, &new, false, "root payload mode");
    }
    let mut new = old.clone();
    new.timeline.tracks[1].clips[0].id = ClipId(100);
    assert_both(
        &old,
        &new,
        false,
        "same source under a different declaration ID",
    );
}

#[test]
fn adding_or_removing_a_declaration_invalidates_even_without_new_source_keys() {
    let old = project();
    let mut added = old.clone();
    insert_annotation(
        &mut added.timeline,
        1,
        Annotation::audio_level_bars(),
        Time::from_seconds(3.0),
    );
    assert_both(
        &old,
        &added,
        false,
        "second declaration of the existing Composition key",
    );
    let mut removed = old.clone();
    removed.timeline.tracks[1].clips.clear();
    assert_both(&old, &removed, false, "removed declaration");
}

#[test]
fn ancestor_source_clocks_invalidate_even_when_the_group_track_is_hidden() {
    let mut old = project();
    old.timeline.tracks[2].hidden = true;
    let changes: [fn(&mut Clip); 5] = [
        |clip| clip.start = Time::from_millis(100),
        |clip| clip.duration = Time::from_seconds(1.0),
        |clip| clip.source_in = Time::from_millis(100),
        |clip| clip.source_len = Some(Time::from_seconds(7.0)),
        |clip| clip.speed = Speed::STILL,
    ];
    for (index, change) in changes.into_iter().enumerate() {
        let mut new = old.clone();
        change(&mut new.timeline.tracks[2].clips[0]);
        assert_both(&old, &new, false, &format!("hidden group clock {index}"));
    }
}

#[test]
fn track_audio_dsp_and_media_metadata_changes_cannot_reuse_history() {
    let old = project();
    let changes: [fn(&mut Project); 14] = [
        |p| p.timeline.tracks[0].volume = 0.5,
        |p| p.timeline.tracks[0].muted = true,
        |p| p.timeline.tracks[0].ducking = Some(Default::default()),
        |p| p.timeline.tracks[0].clips[0].audio.pitch = 2.0,
        |p| p.timeline.tracks[0].clips[0].audio.keep_pitch = false,
        |p| p.timeline.tracks[0].clips[0].audio.fade_in = Time::from_millis(100),
        |p| p.timeline.tracks[0].clips[0].audio.volume.value = 0.7,
        |p| child(p).tracks[0].clips[0].audio.effects.compressor = Some(Default::default()),
        |p| p.timeline.tracks[0].clips[0].source_in = Time::from_millis(50),
        |p| p.media[0].path = "other-metadata-only.wav".into(),
        |p| p.media[0].cursor = Some("other-metadata-only.cursor".into()),
        |p| p.media[0].info.file_size += 1,
        |p| p.settings.frame_rate = FrameRate::FPS_24,
        |p| p.settings.sample_rate = 44_100,
    ];
    for (index, change) in changes.into_iter().enumerate() {
        let mut new = old.clone();
        change(&mut new);
        assert_both(
            &old,
            &new,
            false,
            &format!("audible/identity change {index}"),
        );
    }
}

#[test]
fn malformed_routing_cannot_be_hidden_by_a_compatible_old_manifest() {
    let old = project();
    let mut new = old.clone();
    new.timeline.tracks[1].clips[0].id = new.timeline.tracks[0].clips[0].id;
    assert_both(&old, &new, false, "ambiguous local clip ID");
    let mut new = old.clone();
    root_annotation(&mut new).kind = AnnotationKind::Shape(ShapeKind::Rectangle);
    root_annotation(&mut new).audio_source = Binding::TrackPreMaster(new.timeline.tracks[0].id);
    assert_both(&old, &new, false, "nonvisualizer binding");
    let mut new = old.clone();
    let nested = child(&mut new);
    nested.tracks[1].id = nested.tracks[0].id;
    assert_both(&old, &new, false, "ambiguous bound track ID");
}
