use ct_app::{export_presets::ExportOptions, html_export};
use ct_i18n::Language;
use ct_model::captions::CaptionFade;
use ct_model::{Clip, ClipSource, FrameRate, Group, Project, Speed, Time, Timeline};
use std::{collections::BTreeMap, fs::File, io::Read, path::Path, sync::atomic::AtomicBool};

pub const TITLE: &str = "Generated <video> & \"é Б\"";
pub const FIRST: &str = "First </script><img src=x onerror=alert(1)> & \"α\"";
pub const SECOND: &str = "Root & child · Child Б";

pub fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

pub fn project() -> Project {
    let mut p = Project::default();
    p.settings.canvas = [96, 64];
    p.settings.frame_rate = FrameRate::new(30_000, 1_001);
    p.settings.background = [14, 25, 36, 255];
    p.timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(4000),
                ClipSource::Color([24, 48, 96, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let mut child = Timeline::with_tracks(1);
    child
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(6000),
                ClipSource::Color([170, 40, 30, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    child.add_marker(ms(3000), "Child Б");
    child.add_marker(ms(500), "Trimmed child point");
    let mut group = Clip::new(
        ms(1000),
        ms(2000),
        ClipSource::Group(Box::new(Group::new(child))),
        ms(1000),
        Some(ms(6000)),
    );
    group.speed = Speed::from_factor(2.0);
    p.timeline.insert_clip(1, group).unwrap();
    p.timeline.add_marker(ms(100), "Outside export");
    p.timeline.add_marker(ms(1000), FIRST);
    p.timeline.add_marker(ms(2000), "Root & child");
    p.timeline.add_marker(ms(3000), "");
    p.timeline.add_marker(ms(3500), "At exclusive end");
    p.timeline.captions.add(ms(750), ms(2750), "Fade α".into());
    let cue = &mut p.timeline.captions.cues[0];
    cue.style.text.size = 14.0;
    cue.style.text.padding = 2.0;
    cue.style.margin = 3.0;
    cue.fade = Some(CaptionFade::with_durations(ms(2000), ms(500), ms(500)).unwrap());
    p.timeline.validate().unwrap();
    p
}

pub fn options() -> ExportOptions {
    let mut options = ExportOptions {
        hardware: false,
        fast_start: true,
        exact_size: Some([96, 64]),
        frame_rate: Some(FrameRate::new(12, 1)),
        range: Some((ms(500), ms(3500))),
        ..Default::default()
    };
    options.customize();
    options.custom.audio = None;
    options
}

pub fn extract(path: &Path, directory: &Path) -> BTreeMap<String, Vec<u8>> {
    assert!(std::fs::metadata(path).unwrap().len() < 1024 * 1024);
    let mut zip = zip::ZipArchive::new(File::open(path).unwrap()).unwrap();
    assert_eq!(zip.len(), 4);
    let mut contents = BTreeMap::new();
    for index in 0..zip.len() {
        let mut file = zip.by_index(index).unwrap();
        let name = file.name().unwrap().into_owned();
        assert!(["index.html", "player.css", "player.js", "video.mp4"].contains(&name.as_str()));
        assert_eq!(file.compression(), zip::CompressionMethod::Stored);
        assert!(file.size() < 1024 * 1024);
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).unwrap();
        assert!(contents.insert(name.clone(), bytes.clone()).is_none());
        std::fs::write(directory.join(name), bytes).unwrap();
    }
    contents
}

pub fn export_fixture(directory: &Path, language: Language) -> BTreeMap<String, Vec<u8>> {
    std::fs::create_dir(directory).unwrap();
    let path = directory.join("package.zip");
    let p = project();
    let job = html_export::build_job(&p, &options(), path.clone(), TITLE, language).unwrap();
    html_export::export_new_file(&p, &job, &AtomicBool::new(false), |_| {}).unwrap();
    extract(&path, directory)
}
