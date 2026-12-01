use super::*;
use ct_model::ClipSource;

pub(super) fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

pub(super) fn project() -> Project {
    let mut project = fixture::project();
    for (start, end, text) in [
        (0, 2500, "A earlier and longer"),
        (1000, 2000, "B later and shorter"),
        (2750, 3500, "right"),
        (0, 1500, "touching left"),
        (3000, 4000, "touching end"),
    ] {
        project
            .timeline
            .captions
            .add(ms(start), ms(end), text.into());
    }
    let ClipSource::Group(group) = &mut project.timeline.tracks[0].clips[0].source else {
        unreachable!()
    };
    group.timeline.captions.add(
        ms(2000),
        ms(3000),
        "Child <b>Б</b> &amp; &lt;b&gt;literal&lt;/b&gt;\n</template><script>alert('x')</script>"
            .into(),
    );
    project.timeline.validate().unwrap();
    project
}

pub(super) fn options() -> ExportOptions {
    let mut options = fixture::options();
    options.captions = CaptionExport::Soft;
    options
}

/// Tests below independently exercise document/publish behavior even while the
/// old public profile validator still refuses Soft. No production seam is added.
pub(super) fn soft_job(project: &Project, directory: &std::path::Path) -> HtmlJob {
    let mut job = fixture::job(project, directory);
    job.video.captions = CaptionExport::Soft;
    job
}

pub(super) fn read_html(path: &std::path::Path) -> String {
    let file = fs::File::open(path).unwrap();
    let mut zip = zip::ZipArchive::new(file).unwrap();
    assert_eq!(zip.len(), 4);
    let mut html = String::new();
    let mut entry = zip.by_name("index.html").unwrap();
    assert!(entry.size() <= 4 * 1024 * 1024);
    entry.read_to_string(&mut html).unwrap();
    html
}
