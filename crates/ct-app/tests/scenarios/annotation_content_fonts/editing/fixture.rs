use super::*;

pub(super) fn install(h: &mut Harness<'static, Option<EditorApp>>) -> ClipId {
    let id = app(h)
        .add_annotation(Annotation::text(ORIGINAL), None, Time::from_seconds(3.25))
        .unwrap();
    let neighbor = app(h)
        .add_annotation(
            Annotation::text("ASCII locked neighbor"),
            None,
            Time::from_seconds(3.25),
        )
        .unwrap();
    app(h)
        .edit(
            "Annotation content fixture styles and locked neighbor",
            |project| {
                let at = project.timeline.find(id).unwrap();
                let clip = &mut project.timeline.tracks[at.track].clips[at.index];
                clip.transform.position.value = [-31.0, 17.0];
                clip.transform.scale.value = 0.9;
                clip.transform.rotation.value = 7.5;
                clip.transform.opacity.value = 0.8;
                let ClipSource::Annotation(annotation) = &mut clip.source else {
                    panic!("generated annotation source");
                };
                annotation.size = [320.0, 140.0];
                annotation.style.fill = Some([24, 54, 94, 210]);
                annotation.style.corner_radius = 11.0;
                annotation.style.shadow = Some(ct_model::annotation::Shadow::default());
                let text = annotation.text.as_mut().unwrap();
                text.size = 31.0;
                text.bold = true;
                text.italic = true;
                text.padding = 17.0;
                text.line_height = 1.3;
                text.color = [240, 230, 220, 255];
                let other = project.timeline.find(neighbor).unwrap();
                assert_ne!(at.track, other.track);
                project.timeline.tracks[other.track].locked = true;
                Ok(())
            },
        )
        .unwrap();
    app(h).settings.show_tools = false;
    app(h).settings.show_properties = true;
    app(h).state.selection = vec![id];
    app(h).state.playhead = Time::ZERO;
    // The pending initial timeline fit is allowed. Both visible annotation
    // headings and both timeline first lines are ASCII throughout this test.
    id
}
