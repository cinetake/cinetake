//! Shared delivery validation keeps media codecs and package output separate.
use ct_app::{
    cli::parse_export_args,
    export_delivery::{self, Delivery},
    export_presets::{ExportOptions, Format},
};
use ct_engine::captions::CaptionExport;
use ct_i18n::Language;
use ct_model::{Clip, ClipSource, Project, Time};

fn project() -> Project {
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
    project
}

fn parse(args: &[&str]) -> Result<ct_app::cli::ExportArgs, String> {
    parse_export_args(
        &args
            .iter()
            .map(|value| (*value).to_owned())
            .collect::<Vec<_>>(),
    )
}

#[test]
fn cli_delivery_is_explicit_and_does_not_change_default_media_inference() {
    let file = parse(&["fixture.project", "out.mp4", "--software"]).unwrap();
    assert_eq!(file.delivery, Delivery::File);
    assert_eq!(file.options.format, Format::Mp4H264);
    let explicit = parse(&[
        "fixture.project",
        "out.mp4",
        "--software",
        "--delivery",
        "file",
    ])
    .unwrap();
    assert_eq!(file, explicit);
    let html = parse(&[
        "fixture.project",
        "out.ZIP",
        "--delivery",
        "html",
        "--software",
        "--no-chapters",
        "--captions",
        "off",
    ])
    .unwrap();
    assert_eq!(html.delivery, Delivery::Html5);
    assert_eq!(html.options.format, Format::Mp4H264);
    assert!(!html.options.chapters);
    assert_eq!(html.options.captions, CaptionExport::Off);
    assert!(!html.options.hardware);
    for args in [
        vec!["fixture.project", "out.zip"],
        vec!["fixture.project", "out.mp4", "--delivery", "html"],
        vec!["fixture.project", "out.zip", "--delivery", "unknown"],
        vec!["fixture.project", "out.zip", "--delivery"],
    ] {
        assert!(parse(&args).is_err(), "unexpectedly accepted {args:?}");
    }
}

#[test]
fn delivery_profile_rejection_does_not_rewrite_valid_file_options() {
    let directory = tempfile::tempdir().unwrap();
    let project = project();
    let mut ass = ExportOptions {
        hardware: false,
        captions: CaptionExport::Ass,
        ..Default::default()
    };
    ass.customize();
    ass.custom.container = ct_media::Container::Matroska;
    let cases = [
        ass,
        ExportOptions {
            hardware: false,
            format: Format::Mp4Hevc,
            ..Default::default()
        },
        ExportOptions {
            hardware: false,
            format: Format::WebmVp9,
            ..Default::default()
        },
        ExportOptions {
            hardware: false,
            format: Format::AudioM4a,
            ..Default::default()
        },
    ];
    for options in cases {
        let before = options.clone();
        assert!(
            export_delivery::validate_render_job(
                &project,
                &options,
                Delivery::Html5,
                directory.path().join("out.zip")
            )
            .is_err()
        );
        assert_eq!(options, before);
        let file = export_delivery::build(
            &project,
            &options,
            Delivery::File,
            directory
                .path()
                .join(format!("out.{}", options.extension())),
            "Unused title",
            Language::English,
        )
        .unwrap();
        let expected =
            ct_app::export_presets::build_job(&project, &options, file.render_job().path.clone())
                .unwrap();
        assert_eq!(file.render_job(), &expected);
    }
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
    directory.close().unwrap();
}

#[test]
fn html_profile_keeps_source_range_and_forces_only_its_private_fast_start() {
    let directory = tempfile::tempdir().unwrap();
    let project = project();
    let mut options = ExportOptions {
        hardware: false,
        range: Some((Time::from_millis(250), Time::from_millis(750))),
        chapters: false,
        captions: CaptionExport::Soft,
        ..Default::default()
    };
    options.customize();
    options.custom.audio = None;
    let before = options.clone();
    let path = directory.path().join("out.zip");
    let prepared = export_delivery::build(
        &project,
        &options,
        Delivery::Html5,
        path.clone(),
        "A <title> & Б",
        Language::German,
    )
    .unwrap();
    assert_eq!(prepared.render_job().range, options.range.unwrap());
    assert_eq!(prepared.render_job().path, path);
    assert!(prepared.render_job().mux.fast_start);
    assert!(!prepared.render_job().chapters);
    assert_eq!(prepared.render_job().captions, CaptionExport::Soft);
    assert_eq!(options, before);
    assert!(!options.fast_start);
    assert_eq!(Delivery::Html5.extension(&options), "zip");
    assert_eq!(Delivery::File.extension(&options), "mp4");
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
    directory.close().unwrap();
}
