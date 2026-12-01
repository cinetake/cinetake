//! Export presets and custom requests are validated before creating output files.

use ct_app::cli::parse_export_args;
use ct_app::export_presets::{
    AudioCodec, ExportOptions, ExportPreset, Format, ValidationError, VideoCodec, build_job,
    validate_destination,
};
use ct_engine::export::{ExportKind, OutputFit, PassMode};
use ct_media::{Container, RateControl};
use ct_model::{Clip, ClipSource, FrameRate, Project, Time};

#[test]
fn html_delivery_is_explicit_and_accepted_by_the_real_cli_parser() {
    let args = |text: &str| {
        text.split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert!(parse_export_args(&args("input.ctproj output.zip")).is_err());
    let parsed = parse_export_args(&args(
        "input.ctproj output.zip --delivery html --software --no-chapters --captions burn",
    ));
    assert!(
        parsed.is_ok(),
        "explicit HTML delivery must parse: {parsed:?}"
    );
    let parsed = parsed.unwrap();
    assert_eq!(parsed.options.format, Format::Mp4H264);
    assert!(!parsed.options.chapters);
    assert!(parse_export_args(&args("input.ctproj output.zip --delivery unknown")).is_err());
}

fn project() -> Project {
    let mut p = Project::default();
    p.timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(1.0),
                ClipSource::Color([200, 40, 10, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    p
}

#[test]
fn export_ranges_refuse_an_unrepresentable_content_end() {
    let mut project = project();
    let range = (Time::from_millis(100), Time::from_millis(500));
    let mut options = ExportOptions {
        hardware: false,
        range: Some(range),
        ..Default::default()
    };
    let job = build_job(&project, &options, "result.mp4".into()).unwrap();
    assert_eq!(job.range, range);

    project.timeline.tracks[0].clips[0].start = Time::MAX;
    for range in [None, Some(range)] {
        options.range = range;
        assert_eq!(
            build_job(&project, &options, "result.mp4".into()).unwrap_err(),
            ValidationError::Range
        );
    }
}

#[test]
fn named_presets_define_geometry_and_web_container_policy() {
    for (preset, size) in [
        (ExportPreset::Hd1080, [1920, 1080]),
        (ExportPreset::Uhd4k, [3840, 2160]),
        (ExportPreset::Hd720, [1280, 720]),
        (ExportPreset::Vertical, [1080, 1920]),
        (ExportPreset::Web, [1280, 720]),
    ] {
        let mut options = ExportOptions::default();
        options.apply_preset(preset);
        options.hardware = false;
        let job = build_job(&project(), &options, "result.mp4".into()).unwrap();
        assert_eq!(job.size, size);
        assert_eq!(job.fit, OutputFit::Contain);
        assert_eq!(job.mux.fast_start, preset == ExportPreset::Web);
    }
    let mut options = ExportOptions::default();
    options.apply_preset(ExportPreset::Archive);
    let job = build_job(&project(), &options, "archive.mov".into()).unwrap();
    assert_eq!(job.mux.container, Container::Mov);
    assert!(matches!(job.kind, ExportKind::Video { ref encoder, .. } if encoder == "prores_ks"));
}

#[test]
fn custom_matrix_size_rate_and_pass_validation_are_explicit() {
    let mut options = ExportOptions::default();
    options.customize();
    options.hardware = false;
    options.custom.container = Container::WebM;
    options.custom.video = Some(VideoCodec::Vp9);
    options.custom.audio = Some(AudioCodec::Opus);
    options.exact_size = Some([640, 360]);
    options.frame_rate = Some(FrameRate::FPS_29_97);
    options.custom.rate = Some(RateControl::Vbr {
        average: 1_000_000,
        max: 2_000_000,
        buffer: 4_000_000,
    });
    options.custom.passes = PassMode::Two;
    let job = build_job(&project(), &options, "out.webm".into()).unwrap();
    assert_eq!(job.size, [640, 360]);
    assert_eq!(job.frame_rate, FrameRate::FPS_29_97);
    assert!(matches!(
        job.kind,
        ExportKind::Video {
            passes: PassMode::Two,
            ..
        }
    ));
    options.custom.audio = Some(AudioCodec::Aac);
    assert!(build_job(&project(), &options, "out.webm".into()).is_err());
    options.custom.audio = Some(AudioCodec::Opus);
    for size in [[0, 360], [641, 360], [640, 361], [20_000, 20_000]] {
        options.exact_size = Some(size);
        assert!(build_job(&project(), &options, "out.webm".into()).is_err());
    }
    options.exact_size = Some([640, 360]);
    options.custom.rate = Some(RateControl::Quality(30));
    assert!(build_job(&project(), &options, "out.webm".into()).is_err());
    options.custom.passes = PassMode::Single;
    options.captions = ct_engine::captions::CaptionExport::Soft;
    assert!(build_job(&project(), &options, "out.webm".into()).is_err());
}

#[test]
fn cli_keeps_aliases_and_accepts_custom_rational_fps_and_flac() {
    let args = |text: &str| {
        text.split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let legacy = parse_export_args(&args("p.ctproj out.mkv --format hevc --software")).unwrap();
    assert_eq!(legacy.options.format, Format::Mp4Hevc);
    let parsed = parse_export_args(&args(
        "p.ctproj out.webm --container webm --video vp9 --audio opus --resolution 640x360 --fps 30000/1001 --rate vbr --bitrate 1000000 --max-bitrate 2000000 --two-pass --software",
    ))
    .unwrap();
    let job = build_job(&project(), &parsed.options, parsed.output).unwrap();
    assert_eq!(job.frame_rate, FrameRate::FPS_29_97);
    assert_eq!(job.size, [640, 360]);
    let flac = parse_export_args(&args("p.ctproj out.flac")).unwrap();
    let job = build_job(&project(), &flac.options, flac.output).unwrap();
    assert!(matches!(job.kind, ExportKind::Audio(ref settings) if settings.encoder == "flac"));
    assert!(parse_export_args(&args("p.ctproj out.mp4 --fps 30/0")).is_err());
    assert!(parse_export_args(&args("p.ctproj out.mp4 --rate crf --bitrate 1000000")).is_err());
    assert!(
        parse_export_args(&args(
            "p.ctproj out.mp4 --rate cbr --bitrate 1000000 --max-bitrate 2000000"
        ))
        .is_err()
    );
}

#[test]
fn destinations_never_replace_project_or_existing_source_files() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("recording.mp4");
    std::fs::write(&source, b"source bytes").unwrap();
    let saved = dir.path().join("project.ctproj");
    std::fs::write(&saved, b"project bytes").unwrap();
    let mut p = project();
    p.media.push(ct_model::MediaItem {
        id: ct_model::MediaId(1),
        name: "Protected source".into(),
        path: source.clone(),
        cursor: None,
        info: ct_model::MediaInfo {
            duration: Time::from_seconds(1.0),
            container: "mp4".into(),
            video: vec![],
            audio: vec![],
            file_size: 12,
            is_still_image: false,
        },
        provenance: None,
    });
    assert_eq!(
        build_job(&p, &ExportOptions::default(), source.clone()).unwrap_err(),
        ct_app::export_presets::ValidationError::Source
    );
    assert!(validate_destination(&p, Some(&saved), &source).is_err());
    assert!(validate_destination(&p, Some(&saved), &saved).is_err());
    assert!(validate_destination(&p, Some(&saved), &dir.path().join("fresh.mp4")).is_ok());
    assert_eq!(std::fs::read(source).unwrap(), b"source bytes");
    assert_eq!(std::fs::read(saved).unwrap(), b"project bytes");
}

#[test]
fn invalid_rates_and_frame_rates_never_produce_a_job() {
    let mut options = ExportOptions {
        hardware: false,
        ..Default::default()
    };
    options.customize();
    for rate in [
        RateControl::Quality(52),
        RateControl::Cbr {
            bitrate: 0,
            buffer: 10_000,
        },
        RateControl::Vbr {
            average: 10_000,
            max: 9_000,
            buffer: 20_000,
        },
    ] {
        options.custom.rate = Some(rate);
        assert!(build_job(&project(), &options, "invalid.mp4".into()).is_err());
    }
    options.custom.rate = None;
    for rate in [
        FrameRate { num: 0, den: 1 },
        FrameRate { num: 30, den: 0 },
        FrameRate::new(241, 1),
    ] {
        options.frame_rate = Some(rate);
        assert!(build_job(&project(), &options, "invalid.mp4".into()).is_err());
    }
}

#[test]
fn rate_buffers_fit_the_native_encoder_integer_without_truncation() {
    let mut options = ExportOptions {
        hardware: false,
        ..Default::default()
    };
    options.customize();
    for buffer in [i32::MAX as u64, i32::MAX as u64 + 1] {
        for rate in [
            RateControl::Cbr {
                bitrate: 1_000_000,
                buffer,
            },
            RateControl::Vbr {
                average: 1_000_000,
                max: 2_000_000,
                buffer,
            },
        ] {
            options.custom.rate = Some(rate);
            let result = build_job(&project(), &options, "buffer.mp4".into());
            if buffer == i32::MAX as u64 {
                assert!(result.is_ok());
            } else {
                assert_eq!(
                    result.unwrap_err(),
                    ct_app::export_presets::ValidationError::Rate
                );
            }
        }
    }
}

#[test]
fn changing_ui_codecs_clears_unavailable_flags_but_preserves_explicit_captions() {
    let mut options = ExportOptions::default();
    options.apply_preset(ExportPreset::Web);
    options.customize();
    options.custom.container = Container::WebM;
    options.custom.video = Some(VideoCodec::Vp9);
    options.custom.audio = Some(AudioCodec::Opus);
    options.custom.rate = Some(RateControl::Vbr {
        average: 1_000_000,
        max: 2_000_000,
        buffer: 4_000_000,
    });
    options.custom.passes = PassMode::Two;
    assert!(options.fast_start && options.hardware);
    assert!(build_job(&project(), &options, "web.webm".into()).is_err());
    options.normalize_ui_flags();
    assert!(!options.fast_start && !options.hardware);
    assert!(build_job(&project(), &options, "web.webm".into()).is_ok());

    options.captions = ct_engine::captions::CaptionExport::Ass;
    options.normalize_ui_flags();
    assert_eq!(options.captions, ct_engine::captions::CaptionExport::Ass);
    assert_eq!(
        build_job(&project(), &options, "web.webm".into()).unwrap_err(),
        ct_app::export_presets::ValidationError::Captions
    );
}
