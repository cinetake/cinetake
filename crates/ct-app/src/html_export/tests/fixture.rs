use super::*;
use ct_model::{Clip, ClipSource, FrameRate, Group, Speed, Time, Timeline};

pub(super) fn project() -> Project {
    let mut child = Timeline::with_tracks(1);
    child
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(6.0),
                ClipSource::Color([24, 88, 160, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    child.add_marker(Time::from_seconds(3.0), "Nested <tag> & \"α\"");
    child.add_marker(Time::from_seconds(4.0), "");
    let mut wrapper = Clip::new(
        Time::from_seconds(1.0),
        Time::from_seconds(2.0),
        ClipSource::Group(Box::new(Group::new(child))),
        Time::from_seconds(1.0),
        Some(Time::from_seconds(6.0)),
    );
    wrapper.speed = Speed::from_factor(2.0);
    let mut project = Project::default();
    project.settings.canvas = [64, 48];
    project.settings.frame_rate = FrameRate::new(10, 1);
    project.timeline.insert_clip(0, wrapper).unwrap();
    project
        .timeline
        .add_marker(Time::from_seconds(2.0), "Root </script> 'β'");
    project
        .timeline
        .add_marker(Time::from_seconds(3.0), "Excluded");
    project.timeline.validate().unwrap();
    project
}

pub(super) fn options() -> ExportOptions {
    let mut options = ExportOptions {
        hardware: false,
        range: Some((Time::from_seconds(1.5), Time::from_seconds(3.0))),
        ..Default::default()
    };
    options.customize();
    options.custom.audio = None;
    options
}

pub(super) fn job(project: &Project, directory: &std::path::Path) -> HtmlJob {
    build_job(
        project,
        &options(),
        directory.join("delivery.zip"),
        "Lesson </title> & \"quoted\"",
        Language::English,
    )
    .unwrap()
}

pub(super) fn render(
    _project: &Project,
    job: &ExportJob,
    _cancel: &AtomicBool,
    progress: &mut dyn FnMut(ct_engine::export::Progress),
) -> Result<()> {
    assert_eq!(
        job.path.extension().unwrap(),
        "mp4",
        "ZIP never reaches render"
    );
    assert!(job.mux.fast_start);
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&job.path)?;
    file.write_all(&vec![0x5a; archive::BUFFER_BYTES + 17])?;
    progress(ct_engine::export::Progress {
        done: 1,
        total: 1,
        elapsed: std::time::Duration::ZERO,
    });
    Ok(())
}

pub(super) fn run(
    project: &Project,
    job: &HtmlJob,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Progress),
) -> Result<()> {
    publish::run_using(
        project,
        job,
        cancel,
        progress,
        render,
        |out, docs, video, cancel, progress| archive::write(out, docs, video, cancel, progress),
    )
}

pub(super) fn names(directory: &std::path::Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}
