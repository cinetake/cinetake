use super::*;

pub(super) const TITLE: &str = "Lesson α Б";
pub(super) const ROOT_CUE: &str = "ROOT &lt;b&gt;literal&lt;/b&gt; &amp; &quot;quote&quot;";

fn color(timeline: &mut Timeline, duration: i64, color: [u8; 4]) {
    timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(duration),
                ClipSource::Color(color),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
}

pub(super) fn document() -> Project {
    let mut project = Project::default();
    project.settings.canvas = [96, 64];
    project.settings.frame_rate = FrameRate::new(10, 1);
    color(&mut project.timeline, 1200, [40, 80, 160, 255]);
    let cue = project
        .timeline
        .captions
        .add(Time::ZERO, Time::from_millis(200), ROOT_CUE.into());
    project.timeline.captions.cue_mut(cue).unwrap().fade = Some(
        ct_model::captions::CaptionFade::with_durations(
            Time::from_millis(200),
            Time::from_millis(50),
            Time::from_millis(50),
        )
        .unwrap(),
    );
    project.timeline.captions.add(
        Time::from_millis(1100),
        Time::from_millis(1200),
        "TAIL".into(),
    );
    project
        .timeline
        .add_marker(Time::from_millis(100), "Opening");
    project.timeline.add_marker(Time::from_millis(1100), "");

    let mut child = Timeline::with_tracks(1);
    color(&mut child, 1500, [180, 40, 60, 255]);
    child.captions.add(
        Time::from_millis(300),
        Time::from_millis(700),
        "CHILD".into(),
    );
    child.add_marker(Time::from_millis(500), "Child & <tag>");
    let mut group = Clip::new(
        Time::from_millis(200),
        Time::from_millis(600),
        ClipSource::Group(Box::new(Group::new(child))),
        Time::from_millis(100),
        Some(Time::from_millis(1500)),
    );
    group.speed = Speed::from_factor(2.0);
    project.timeline.insert_clip(1, group).unwrap();

    let mut frozen = Timeline::with_tracks(1);
    color(&mut frozen, 600, [20, 140, 60, 255]);
    frozen.captions.add(
        Time::from_millis(300),
        Time::from_millis(500),
        "FROZEN".into(),
    );
    frozen.captions.add(
        Time::ZERO,
        Time::from_millis(400),
        "exclusive frozen end".into(),
    );
    let mut group = Clip::new(
        Time::from_millis(800),
        Time::from_millis(200),
        ClipSource::Group(Box::new(Group::new(frozen))),
        Time::from_millis(400),
        Some(Time::from_millis(600)),
    );
    group.speed = Speed::STILL;
    project.timeline.insert_clip(1, group).unwrap();
    project.timeline.validate().unwrap();
    project
}

pub(super) fn item(root: &Path, name: &str, delivery: Delivery, captions: CaptionExport) -> Item {
    let project = root.join(format!("{name}.ctproj"));
    document().save(&project).unwrap();
    let mut options = ExportOptions {
        hardware: false,
        captions,
        ..Default::default()
    };
    options.customize();
    options.custom.audio = None;
    Item {
        project,
        output: root.join(format!("{name}.{}", delivery.extension(&options))),
        options,
        delivery,
    }
}

pub(super) fn render_stub(
    _project: &Project,
    job: &ExportJob,
    _cancel: &AtomicBool,
    progress: &mut dyn FnMut(ct_engine::export::Progress),
) -> Result<(), ExportError> {
    assert_eq!(
        job.path.extension().unwrap(),
        "mp4",
        "ZIP cannot reach the encoder"
    );
    // Larger than the HTML copier's chunk gives a real intermediate packaging
    // callback. This is an owned fake render, not a valid-media assertion.
    fs::write(&job.path, vec![0x5a; 1024 * 1024 + 17]).unwrap();
    progress(ct_engine::export::Progress {
        done: 1,
        total: 1,
        elapsed: std::time::Duration::ZERO,
    });
    Ok(())
}

pub(super) fn archive(path: &Path) -> BTreeMap<String, Vec<u8>> {
    assert!(fs::metadata(path).unwrap().len() < 2 * 1024 * 1024);
    let mut zip = zip::ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
    assert_eq!(zip.len(), 4);
    let mut files = BTreeMap::new();
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).unwrap();
        let name = entry.name().unwrap().into_owned();
        assert!(["index.html", "player.css", "player.js", "video.mp4"].contains(&name.as_str()));
        assert_eq!(entry.compression(), zip::CompressionMethod::Stored);
        assert!(entry.size() < 2 * 1024 * 1024);
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        assert!(files.insert(name, bytes).is_none());
    }
    files
}

pub(super) fn assert_html(html: &str) {
    assert!(html.contains("<html lang=\"de\""));
    assert!(html.contains(&format!("<title>{TITLE}</title>")));
    assert!(html.contains("Inhaltsverzeichnis"));
    assert!(html.contains("Untertitel"));
    assert_eq!(html.matches("data-start=").count(), 3);
    for value in [
        "data-start=\"0.1\" data-end=\"0.4\"",
        "data-start=\"0.4\" data-end=\"1.1\"",
        "data-start=\"1.1\" data-end=\"1.2\"",
        "Child &amp; &lt;tag&gt;",
        "Kapitel 3",
    ] {
        assert!(html.contains(value), "missing literal TOC value {value}");
    }
    assert_eq!(html.matches("data-caption-start=").count(), 4);
    for (start, end, text) in [
        (
            "0",
            "0.2",
            "ROOT &lt;b&gt;literal&lt;/b&gt; &amp; &quot;quote&quot;",
        ),
        ("0.3", "0.5", "CHILD"),
        ("0.8", "1", "FROZEN"),
        ("1.1", "1.2", "TAIL"),
    ] {
        let literal =
            format!("data-caption-start=\"{start}\" data-caption-end=\"{end}\">{text}</span>");
        assert!(html.contains(&literal), "missing literal cue {literal}");
    }
    assert!(!html.contains("exclusive frozen end"));
}

pub(super) fn no_staging(root: &Path) {
    assert!(
        !fs::read_dir(root).unwrap().any(|entry| {
            let name = entry.unwrap().file_name();
            let name = name.to_string_lossy();
            name.starts_with(".ct-export-") || name.starts_with(".ct-html-")
        }),
        "owned staging survived queue completion"
    );
}
