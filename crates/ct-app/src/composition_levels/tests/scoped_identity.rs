//! The real manager must invalidate declarations, not visual-only child styles.
use super::*;
use ct_model::TrackId;
use ct_model::annotation::{AnnotationKind, AudioVisualizerSource as Binding};

fn annotation(project: &mut Project, id: ClipId) -> &mut Annotation {
    let at = project.timeline.find(id).unwrap();
    let ClipSource::Annotation(annotation) =
        &mut project.timeline.tracks[at.track].clips[at.index].source
    else {
        panic!("fixture remains a visualizer");
    };
    annotation
}

#[test]
fn binding_only_change_replaces_history_and_invalidates_captured_candidate() {
    let fixture = support::Fixture::new(2);
    let mut project = fixture.project();
    let id = add_bars(&mut project);
    let mut owner = Running::new(&project);
    let at = support::at_bucket_end(10);
    support::near(owner.peak(at), [0.125, 0.03125], "warm composition prefix");
    let captured = owner.0.stamp();
    let track = project.timeline.tracks[1].id;
    annotation(&mut project, id).audio_source = Binding::TrackPreMaster(track);
    project.timeline.validate().unwrap();
    owner.0.sync(&project, scope(), 2);
    assert_ne!(
        owner.0.stamp(),
        captured,
        "a silent self track is not Composition"
    );
    assert_eq!(
        owner
            .0
            .candidate_status(&egui::Context::default(), captured, at),
        Status::Stale,
        "a captured layout must not borrow the previous binding"
    );
}

#[test]
fn declaration_mode_change_invalidates_even_when_global_strongest_mode_is_unchanged() {
    let fixture = support::Fixture::new(2);
    let mut project = fixture.project();
    let id = add_bars(&mut project);
    project.timeline.add_track(2);
    project
        .timeline
        .insert_clip(
            2,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Annotation(Box::new(Annotation::audio_spectrum())),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let mut owner = Running::new(&project);
    let captured = owner.0.stamp();
    annotation(&mut project, id).kind = AnnotationKind::AudioWaveform;
    project.timeline.validate().unwrap();
    owner.0.sync(&project, scope(), 2);
    assert_ne!(
        owner.0.stamp(),
        captured,
        "changing one declaration cannot hide behind an existing Spectrum source"
    );
}

#[test]
fn child_style_revision_reuses_warmed_audio_identity_and_candidate() {
    let fixture = support::Fixture::new(2);
    let mut child = fixture.project();
    let id = add_bars(&mut child);
    let mut project = support::wrap(child);
    let mut owner = Running::new(&project);
    let at = support::at_bucket_end(10);
    support::near(owner.peak(at), [0.125, 0.03125], "warm nested composition");
    let captured = owner.0.stamp();
    let previous = project.clone();
    let ClipSource::Group(group) = &mut project.timeline.tracks[0].clips[0].source else {
        panic!("fixture remains grouped");
    };
    let at_clip = group.timeline.find(id).unwrap();
    let ClipSource::Annotation(annotation) =
        &mut group.timeline.tracks[at_clip.track].clips[at_clip.index].source
    else {
        panic!("fixture remains an annotation");
    };
    annotation.style.fill = Some([18, 210, 90, 255]);
    annotation.size = [320.0, 180.0];
    group.canvas = Some([800, 450]);
    assert_ne!(project, previous, "the visible candidate really changed");
    owner.0.sync(&project, scope(), 2);
    assert_eq!(
        owner.0.stamp(),
        captured,
        "a nested visual edit cannot restart unchanged audio history"
    );
    support::near(owner.peak(at), [0.125, 0.03125], "reused nested audio");
    assert!(matches!(
        owner
            .0
            .candidate_status(&egui::Context::default(), captured, at),
        Status::Ready(_)
    ));
}

#[test]
fn invalid_new_binding_cannot_expose_previous_success() {
    let fixture = support::Fixture::new(2);
    let mut project = fixture.project();
    let id = add_bars(&mut project);
    let mut owner = Running::new(&project);
    let at = support::at_bucket_end(10);
    support::near(owner.peak(at), [0.125, 0.03125], "previous valid snapshot");
    let captured = owner.0.stamp();
    annotation(&mut project, id).audio_source = Binding::TrackPreMaster(TrackId(u64::MAX));
    owner.0.sync(&project, scope(), 2);
    assert_ne!(owner.0.stamp(), captured);
    owner.0.begin_frame();
    assert!(
        matches!(
            owner.0.status_at(&egui::Context::default(), at, false),
            Status::Unavailable(ScopeError::MissingTrack(TrackId(u64::MAX)))
        ),
        "invalid candidate admission cannot reuse the old known prefix"
    );
    assert_eq!(
        owner
            .0
            .candidate_status(&egui::Context::default(), captured, at),
        Status::Stale
    );
}
