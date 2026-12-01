use ct_model::camera::{CameraError, CameraView, CompositionCamera};
use ct_model::{Animatable, Clip, ClipSource, EditError, Project, Time};

fn scene() -> (Project, Vec<ct_model::ClipId>) {
    let mut project = Project::default();
    let mut ids = Vec::new();
    for index in 0..2 {
        ids.push(
            project
                .timeline
                .insert_clip(
                    index,
                    Clip::new(
                        Time::from_seconds(2.0),
                        Time::from_seconds(3.0),
                        ClipSource::Color([255; 4]),
                        Time::ZERO,
                        None,
                    ),
                )
                .unwrap(),
        );
    }
    project.timeline.camera = Some(CompositionCamera {
        view: Animatable::constant(CameraView {
            center: [0.4, 0.6],
            extent: 0.5,
        }),
    });
    (project, ids)
}

#[test]
fn mixed_camera_tracks_cannot_group_and_rejection_is_atomic() {
    let (mut project, ids) = scene();
    project.timeline.tracks[1].camera_exempt = true;
    project.timeline.tracks[1].hidden = true;
    let before = project.clone();
    assert_eq!(
        project.timeline.group_clips(&ids),
        Err(EditError::Camera(CameraError::MixedTracks))
    );
    assert_eq!(project, before);
}

#[test]
fn uniform_exemption_moves_to_wrapper_and_flattening_restores_it() {
    let (mut project, ids) = scene();
    for track in &mut project.timeline.tracks {
        track.camera_exempt = true;
    }
    let camera = project.timeline.camera.clone();
    let id = project.timeline.group_clips(&ids).unwrap();
    let track = &project.timeline.tracks[project.timeline.find(id).unwrap().track];
    assert!(track.camera_exempt);
    let child = project.timeline.at_path(&[id]).unwrap();
    assert!(child.camera.is_none());
    assert!(child.tracks.iter().all(|track| !track.camera_exempt));
    assert_eq!(project.timeline.camera, camera);
    let children = project.timeline.ungroup_clip(id).unwrap();
    assert!(children.iter().all(|id| {
        project.timeline.tracks[project.timeline.find(*id).unwrap().track].camera_exempt
    }));
}

#[test]
fn fixed_captions_cannot_become_following_through_a_group_wrapper() {
    let (mut project, ids) = scene();
    project.timeline.captions.add(
        Time::from_seconds(2.0),
        Time::from_seconds(4.0),
        "Fixed".into(),
    );
    let before = project.clone();
    assert_eq!(
        project.timeline.group_clips(&ids),
        Err(EditError::Camera(CameraError::CaptionOwnership))
    );
    assert_eq!(project, before);
    project.timeline.captions.camera_follow = true;
    let id = project.timeline.group_clips(&ids).unwrap();
    let child = project.timeline.at_path(&[id]).unwrap();
    assert!(!child.captions.camera_follow);
    assert_eq!(child.captions.cues.len(), 1);
}

#[test]
fn nonneutral_child_camera_cannot_be_flattened_but_identity_can() {
    let (mut project, ids) = scene();
    let camera = project.timeline.camera.clone();
    let id = project.timeline.group_clips(&ids).unwrap();
    project.timeline.at_path_mut(&[id]).unwrap().camera = camera;
    let before = project.clone();
    assert_eq!(
        project.timeline.ungroup_clip(id),
        Err(EditError::Camera(CameraError::ActiveChild))
    );
    assert_eq!(project, before);
    project.timeline.at_path_mut(&[id]).unwrap().camera = Some(CompositionCamera::default());
    project.timeline.ungroup_clip(id).unwrap();
}

#[test]
fn audio_only_track_flags_do_not_force_a_visual_wrapper_role() {
    let (mut project, ids) = scene();
    project.timeline.tracks[1].camera_exempt = true;
    project.timeline.tracks[1].clips[0].source = ClipSource::Media {
        media: ct_model::MediaId(1),
        video_stream: None,
        audio_stream: Some(0),
    };
    project.timeline.tracks[1].clips[0].source_len = Some(Time::from_seconds(10.0));
    let id = project.timeline.group_clips(&ids).unwrap();
    assert!(!project.timeline.tracks[project.timeline.find(id).unwrap().track].camera_exempt);
}

#[test]
fn ungroup_cannot_merge_following_captions_into_a_fixed_parent_lane() {
    let (mut project, ids) = scene();
    project.timeline.captions.camera_follow = true;
    project.timeline.captions.add(
        Time::from_seconds(2.0),
        Time::from_seconds(3.0),
        "Following".into(),
    );
    let id = project.timeline.group_clips(&ids).unwrap();
    project.timeline.captions.camera_follow = false;
    project.timeline.captions.add(
        Time::from_seconds(8.0),
        Time::from_seconds(9.0),
        "Fixed".into(),
    );
    let before = project.clone();
    assert_eq!(
        project.timeline.ungroup_clip(id),
        Err(EditError::Camera(CameraError::CaptionOwnership))
    );
    assert_eq!(project, before);
}

#[test]
fn old_groups_without_a_camera_keep_fixed_caption_behavior() {
    let (mut project, ids) = scene();
    project.timeline.camera = None;
    project.timeline.captions.add(
        Time::from_seconds(2.0),
        Time::from_seconds(3.0),
        "Legacy".into(),
    );
    let id = project.timeline.group_clips(&ids).unwrap();
    project.timeline.ungroup_clip(id).unwrap();
    assert!(!project.timeline.captions.camera_follow);
    assert_eq!(project.timeline.captions.cues.len(), 1);
    assert_eq!(project.required_version(), 3);
}
