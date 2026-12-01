//! Explicit SCORM delivery retains the shared render profile and default file behavior.
use ct_app::{
    cli::parse_export_args,
    export_delivery::{self, Delivery},
    export_presets::{ExportOptions, Format},
};
use ct_engine::captions::CaptionExport;
use ct_i18n::Language;
use ct_model::{Clip, ClipSource, Project, Time};

fn parse(args: &[&str]) -> Result<ct_app::cli::ExportArgs, String> {
    parse_export_args(
        &args
            .iter()
            .map(|value| (*value).to_owned())
            .collect::<Vec<_>>(),
    )
}

#[test]
fn scorm12_is_explicit_and_retains_file_and_html_ids() {
    assert_eq!(
        Delivery::ALL,
        [Delivery::File, Delivery::Html5, Delivery::Scorm12]
    );
    for value in Delivery::ALL {
        assert_eq!(Delivery::from_id(value.id()), Some(value));
    }
    assert_eq!(Delivery::File.id(), "file");
    assert_eq!(Delivery::Html5.id(), "html");
    assert_eq!(Delivery::Scorm12.id(), "scorm12");
    let file = parse(&["fixture.ctproj", "out.mp4"]).unwrap();
    assert_eq!(file.delivery, Delivery::File);
    let html = parse(&["fixture.ctproj", "out.zip", "--delivery", "html"]).unwrap();
    assert_eq!(html.delivery, Delivery::Html5);
    let scorm = parse(&[
        "fixture.ctproj",
        "out.ZIP",
        "--delivery",
        "scorm12",
        "--software",
        "--no-chapters",
        "--captions",
        "soft",
    ])
    .unwrap();
    assert_eq!(scorm.delivery, Delivery::Scorm12);
    assert_eq!(scorm.options.format, Format::Mp4H264);
    assert!(!scorm.options.hardware);
    assert!(!scorm.options.chapters);
    assert_eq!(scorm.options.captions, CaptionExport::Soft);
    for args in [
        vec!["fixture.ctproj", "out.zip"],
        vec!["fixture.ctproj", "out.mp4", "--delivery", "scorm12"],
        vec!["fixture.ctproj", "out.zip", "--delivery", "scorm2004"],
    ] {
        assert!(parse(&args).is_err(), "unexpected acceptance: {args:?}");
    }
}

#[test]
fn scorm12_keeps_render_range_options_and_no_clobber_validation() {
    let directory = tempfile::tempdir().unwrap();
    let mut project = Project::default();
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(1.0),
                ClipSource::Color([17, 81, 143, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let options = ExportOptions {
        hardware: false,
        range: Some((Time::from_millis(250), Time::from_millis(750))),
        chapters: false,
        captions: CaptionExport::Soft,
        ..Default::default()
    };
    let before = options.clone();
    let source = project.clone();
    let path = directory.path().join("out.zip");
    let prepared = export_delivery::build(
        &project,
        &options,
        Delivery::Scorm12,
        path.clone(),
        "A <title> & Б",
        Language::German,
    )
    .unwrap();
    assert!(matches!(
        prepared,
        export_delivery::PreparedExport::Html5(_)
    ));
    assert_eq!(prepared.render_job().range, options.range.unwrap());
    assert_eq!(prepared.render_job().path, path);
    assert!(prepared.render_job().mux.fast_start);
    assert_eq!(prepared.render_job().captions, CaptionExport::Soft);
    assert!(!prepared.render_job().chapters);
    assert_eq!(options, before);
    assert_eq!(project, source);
    assert_eq!(Delivery::Scorm12.extension(&options), "zip");
    assert_eq!(Delivery::File.extension(&options), "mp4");
    let mut ass = options.clone();
    ass.captions = CaptionExport::Ass;
    assert!(
        export_delivery::validate_render_job(&project, &ass, Delivery::Scorm12, path.clone())
            .is_err()
    );
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
    std::fs::write(&path, b"protected destination").unwrap();
    assert!(
        export_delivery::build(
            &project,
            &options,
            Delivery::Scorm12,
            path.clone(),
            "Title",
            Language::English
        )
        .is_err()
    );
    assert_eq!(std::fs::read(&path).unwrap(), b"protected destination");
    directory.close().unwrap();
}
