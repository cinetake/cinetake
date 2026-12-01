use super::*;

pub(super) struct Fixture {
    pub(super) root_marker: MarkerId,
    pub(super) clip: ClipId,
    pub(super) markers: Vec<MarkerId>,
    pub(super) nested: MarkerAddress,
    pub(super) nested_time: Time,
}

impl Fixture {
    pub(super) fn install(h: &mut Ui, count: usize) -> Self {
        assert!((3..=256).contains(&count));
        let mut project = Project::default();
        project.settings.canvas = [640, 360];
        project.timeline = Timeline::with_tracks(2);
        let root_marker = project.timeline.add_marker(Time::ZERO, "Root marker");
        let source_len = Time::from_seconds(12.0 + 2.0 * count as f64);
        let mut source_timeline = Timeline::with_tracks(1);
        source_timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    source_len,
                    ClipSource::Color([35, 85, 140, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        let mut source = Clip::new(
            Time::from_seconds(1.0),
            Time::from_seconds(count as f64 + 1.0),
            ClipSource::Group(Box::new(Group::new(source_timeline))),
            Time::from_seconds(10.0),
            Some(source_len),
        );
        source.speed = Speed::from_ppm(2_000_000);
        source.name = Some("Generated source-clock clip".into());
        let clip = project.timeline.insert_clip(0, source).unwrap();
        let markers = (0..count)
            .map(|index| {
                project
                    .timeline
                    .add_clip_marker(clip, Self::time(index), format!("Marker row {index:03}"))
                    .unwrap()
            })
            .collect::<Vec<_>>();
        for (index, marker) in project
            .timeline
            .clip(clip)
            .unwrap()
            .markers
            .iter()
            .enumerate()
        {
            assert_eq!(marker.source_time, Self::source_time(index));
        }
        let mut child = Timeline::with_tracks(1);
        let mut child_source = Clip::new(
            Time::ZERO,
            Time::from_seconds(20.0),
            ClipSource::Color([80, 45, 100, 255]),
            Time::ZERO,
            None,
        );
        // Deliberately reserve the same numeric ID in this independent local
        // allocator, without adding visible markers or leaving next_id behind.
        child_source.id = loop {
            let reserved = child.new_clip_id();
            if reserved.0 >= clip.0 {
                break reserved;
            }
        };
        assert_eq!(child_source.id, clip);
        let child_clip = child.insert_clip(0, child_source).unwrap();
        let child_marker = child
            .add_clip_marker(child_clip, Time::from_seconds(5.0), "Nested marker")
            .unwrap();
        let mut wrapper = Clip::new(
            Time::from_seconds(300.0),
            Time::from_seconds(8.0),
            ClipSource::Group(Box::new(Group::new(child))),
            Time::from_seconds(2.0),
            Some(Time::from_seconds(20.0)),
        );
        wrapper.speed = Speed::from_ppm(2_000_000);
        wrapper.name = Some("Generated nested owner".into());
        let group = project.timeline.insert_clip(1, wrapper).unwrap();
        let nested = MarkerAddress {
            path: vec![group],
            clip: Some(child_clip),
            id: child_marker,
        };
        let nested_time = Time::from_millis(301_500);
        assert_eq!(
            child_clip, clip,
            "same numeric clip IDs live in distinct scopes"
        );
        assert_eq!(
            child_marker, markers[0],
            "same numeric marker IDs require the complete address"
        );
        project.timeline.validate().unwrap();
        let resolved = project.timeline.resolved_markers();
        assert_eq!(resolved.len(), count + 2);
        for (index, marker) in resolved.iter().skip(1).take(count).enumerate() {
            assert_eq!(marker.time, Self::time(index));
            assert_eq!(
                marker.address,
                MarkerAddress {
                    path: vec![],
                    clip: Some(clip),
                    id: markers[index]
                }
            );
        }
        assert_eq!(resolved.last().unwrap().time, nested_time);
        assert_eq!(resolved.last().unwrap().address, nested);
        app(h).doc = ct_app::document::Document::new(project, None);
        app(h).state.selection.clear();
        app(h).state.markers = Default::default();
        app(h).state.playhead = Time::ZERO;
        app(h).settings.show_tools = false;
        app(h).settings.show_properties = false;
        app(h).state.timeline.request_fit();
        h.run_idle();
        focus(h, Time::ZERO);
        Self {
            root_marker,
            clip,
            markers,
            nested,
            nested_time,
        }
    }

    pub(super) fn root_address(&self) -> MarkerAddress {
        MarkerAddress {
            path: vec![],
            clip: None,
            id: self.root_marker,
        }
    }
    pub(super) fn address(&self, index: usize) -> MarkerAddress {
        MarkerAddress {
            path: vec![],
            clip: Some(self.clip),
            id: self.markers[index],
        }
    }
    pub(super) fn time(index: usize) -> Time {
        Time::from_seconds(1.0 + index as f64)
    }
    pub(super) fn source_time(index: usize) -> Time {
        Time::from_seconds(10.0 + 2.0 * index as f64)
    }
    pub(super) fn marker(&self, h: &mut Ui, address: &MarkerAddress) -> (Time, String) {
        let timeline = app(h).project().timeline.at_path(&address.path).unwrap();
        if let Some(clip) = address.clip {
            let marker = timeline
                .clip(clip)
                .unwrap()
                .markers
                .iter()
                .find(|m| m.id == address.id)
                .unwrap();
            (marker.source_time, marker.label.clone())
        } else {
            let marker = timeline
                .markers
                .iter()
                .find(|m| m.id == address.id)
                .unwrap();
            (marker.time, marker.label.clone())
        }
    }
    pub(super) fn row_label(&self, h: &mut Ui, address: &MarkerAddress) -> String {
        let resolved = app(h).project().timeline.resolved_markers();
        let marker = resolved.iter().find(|m| &m.address == address).unwrap();
        let scope = tr(if address.clip.is_some() {
            "marker-scope-clip"
        } else {
            "marker-scope-timeline"
        });
        format!(
            "{} · {scope} · {}",
            marker.time.timecode(app(h).frame_rate()),
            marker.label
        )
    }
    pub(super) fn flag_label(&self, h: &mut Ui, address: &MarkerAddress) -> String {
        let (_, label) = self.marker(h, address);
        format!(
            "{}: {label}",
            tr(if address.path.is_empty() && address.clip.is_none() {
                "marker-scope-timeline"
            } else {
                "marker-scope-clip"
            })
        )
    }
}
