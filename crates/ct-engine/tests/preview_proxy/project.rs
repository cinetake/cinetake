use super::fixture::Fixture;
use ct_model::{Clip, ClipId, ClipSource, MediaId, MediaItem, Project, Time};

pub trait FixtureProject {
    fn project(&self, stream: usize) -> (Project, ClipId);
}

impl FixtureProject for Fixture {
    fn project(&self, stream: usize) -> (Project, ClipId) {
        let mut project = Project::default();
        project.settings.canvas = [1600, 900];
        project.media.push(MediaItem {
            id: MediaId(1),
            path: self.source.clone(),
            name: "Generated original".into(),
            info: self.info.clone(),
            cursor: None,
            provenance: None,
        });
        let clip = Clip::new(
            Time::ZERO,
            Time::from_millis(1100),
            ClipSource::Media {
                media: MediaId(1),
                video_stream: Some(stream),
                audio_stream: None,
            },
            Time::ZERO,
            Some(self.info.duration),
        );
        let id = project.timeline.insert_clip(0, clip).unwrap();
        (project, id)
    }
}
