use super::ExportArgs;
use crate::export_delivery::Delivery;
use crate::export_presets::{AudioCodec, ExportOptions, ExportPreset, Format, Quality, VideoCodec};
use ct_engine::captions::CaptionExport;
use ct_engine::export::{OutputFit, PassMode};
use ct_media::{Container, RateControl};
use ct_model::FrameRate;
use std::collections::BTreeMap;
use std::path::PathBuf;

pub fn container(value: &str) -> Option<Container> {
    Some(match value {
        "mp4" | "m4a" => Container::Mp4,
        "mkv" | "matroska" => Container::Matroska,
        "mov" => Container::Mov,
        "webm" => Container::WebM,
        "avi" => Container::Avi,
        "gif" => Container::Gif,
        "wav" => Container::Wav,
        "mp3" => Container::Mp3,
        "flac" => Container::Flac,
        "ogg" => Container::Ogg,
        _ => return None,
    })
}
fn number(value: &str, name: &str) -> Result<u64, String> {
    value
        .parse()
        .map_err(|_| format!("invalid {name} '{value}'"))
}
fn frame_rate(value: &str) -> Result<FrameRate, String> {
    let (num, den) = if let Some((num, den)) = value.split_once('/') {
        (number(num, "frame rate")?, number(den, "frame rate")?)
    } else if let Some((whole, fraction)) = value.split_once('.') {
        if fraction.len() > 6 {
            return Err("frame rate has too many decimals".into());
        }
        let den = 10_u64.pow(fraction.len() as u32);
        (
            number(whole, "frame rate")?
                .checked_mul(den)
                .and_then(|v| v.checked_add(fraction.parse().ok()?))
                .ok_or("invalid frame rate")?,
            den,
        )
    } else {
        (number(value, "frame rate")?, 1)
    };
    if num == 0
        || den == 0
        || num > i32::MAX as u64
        || den > i32::MAX as u64
        || !(1.0..=240.0).contains(&(num as f64 / den as f64))
    {
        return Err("frame rate must be between 1 and 240".into());
    }
    Ok(FrameRate::new(num as u32, den as u32))
}
pub fn parse_export_args(args: &[String]) -> Result<ExportArgs, String> {
    let mut positional = Vec::new();
    let mut flags = BTreeMap::<String, String>::new();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        if matches!(
            arg.as_str(),
            "--software" | "--no-chapters" | "--two-pass" | "--fast-start" | "--no-ai-marking"
        ) {
            flags.insert(arg.clone(), "true".into());
        } else if matches!(
            arg.as_str(),
            "--format"
                | "--delivery"
                | "--quality"
                | "--size"
                | "--fps"
                | "--captions"
                | "--preset"
                | "--container"
                | "--video"
                | "--audio"
                | "--resolution"
                | "--rate"
                | "--crf"
                | "--bitrate"
                | "--max-bitrate"
                | "--buffer-size"
                | "--audio-bitrate"
                | "--fit"
                | "--start-ticks"
                | "--end-ticks"
        ) {
            if matches!(arg.as_str(), "--start-ticks" | "--end-ticks") && flags.contains_key(arg) {
                return Err(format!("duplicate option '{arg}'"));
            }
            flags.insert(
                arg.clone(),
                it.next()
                    .ok_or_else(|| format!("{arg} needs a value"))?
                    .clone(),
            );
        } else if arg.starts_with("--") {
            return Err(format!("unknown option '{arg}'"));
        } else {
            positional.push(PathBuf::from(arg));
        }
    }
    let [project, output] =
        <[PathBuf; 2]>::try_from(positional).map_err(|_| "expected PROJECT and OUTPUT")?;
    let delivery = flags
        .get("--delivery")
        .map_or(Ok(Delivery::File), |value| {
            Delivery::from_id(value).ok_or_else(|| format!("unknown delivery '{value}'"))
        })?;
    let mut options = ExportOptions::default();
    let ext = output
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if delivery.is_web_package() && ext != "zip" {
        return Err(ct_i18n::tr("export-html-zip-required"));
    }
    options.format = if let Some(value) = flags.get("--format") {
        Format::from_id(value).ok_or_else(|| format!("unknown format '{value}'"))?
    } else {
        match ext.as_str() {
            "zip" if delivery.is_web_package() => Format::Mp4H264,
            "mp4" | "m4v" => Format::Mp4H264,
            "mkv" => Format::MkvH264,
            "mov" => Format::MovProRes,
            "webm" => Format::WebmVp9,
            "gif" => Format::Gif,
            "m4a" => Format::AudioM4a,
            "mp3" => Format::AudioMp3,
            "wav" => Format::AudioWav,
            "flac" => Format::AudioFlac,
            "avi" | "ogg" => Format::Custom,
            _ if flags.contains_key("--container") || flags.contains_key("--preset") => {
                Format::Mp4H264
            }
            _ => return Err("cannot guess output format; use --format or --container".into()),
        }
    };
    if let Some(value) = flags.get("--preset") {
        options.apply_preset(
            ExportPreset::from_id(value).ok_or_else(|| format!("unknown preset '{value}'"))?,
        );
    }
    if options.format == Format::Custom {
        if ext == "avi" {
            options.custom.container = Container::Avi;
            options.custom.audio = Some(AudioCodec::Pcm);
        }
        if ext == "ogg" {
            options.custom.container = Container::Ogg;
            options.custom.video = None;
            options.custom.audio = Some(AudioCodec::Opus);
        }
    }
    if flags.keys().any(|key| {
        matches!(
            key.as_str(),
            "--container"
                | "--video"
                | "--audio"
                | "--rate"
                | "--crf"
                | "--bitrate"
                | "--max-bitrate"
                | "--buffer-size"
                | "--two-pass"
                | "--audio-bitrate"
        )
    }) {
        options.customize();
    }
    if let Some(value) = flags.get("--container") {
        options.custom.container =
            container(value).ok_or_else(|| format!("unknown container '{value}'"))?;
    }
    if let Some(value) = flags.get("--video") {
        options.custom.video = if value == "none" {
            None
        } else {
            Some(
                VideoCodec::from_id(value)
                    .ok_or_else(|| format!("unknown video codec '{value}'"))?,
            )
        };
    }
    if let Some(value) = flags.get("--audio") {
        options.custom.audio = if value == "none" {
            None
        } else {
            Some(
                AudioCodec::from_id(value)
                    .ok_or_else(|| format!("unknown audio codec '{value}'"))?,
            )
        };
    }
    if let Some(value) = flags.get("--quality") {
        options.quality = match value.as_str() {
            "best" => Quality::Best,
            "high" => Quality::High,
            "medium" => Quality::Medium,
            "small" => Quality::Small,
            _ => return Err(format!("unknown quality '{value}'")),
        };
    }
    if let Some(value) = flags.get("--size") {
        options.short_side =
            Some(u32::try_from(number(value, "size")?).map_err(|_| "size too large")?);
        options.exact_size = None;
    }
    if let Some(value) = flags.get("--resolution") {
        let (w, h) = value
            .split_once('x')
            .ok_or("resolution must be WIDTHxHEIGHT")?;
        options.exact_size = Some([
            u32::try_from(number(w, "width")?).map_err(|_| "width too large")?,
            u32::try_from(number(h, "height")?).map_err(|_| "height too large")?,
        ]);
        options.short_side = None;
    }
    if let Some(value) = flags.get("--fps") {
        options.frame_rate = Some(frame_rate(value)?);
    }
    if let Some(value) = flags.get("--fit") {
        options.fit = match value.as_str() {
            "contain" => OutputFit::Contain,
            "cover" => OutputFit::Cover,
            "stretch" => OutputFit::Stretch,
            _ => return Err("fit must be contain, cover or stretch".into()),
        };
    }
    if let Some(value) = flags.get("--captions") {
        options.captions = match value.as_str() {
            "off" => CaptionExport::Off,
            "burn" => CaptionExport::BurnIn,
            "soft" => CaptionExport::Soft,
            "ass" => CaptionExport::Ass,
            _ => return Err(format!("unknown caption mode '{value}'")),
        };
    }
    let bitrate = flags
        .get("--bitrate")
        .map(|v| number(v, "bitrate"))
        .transpose()?;
    let max = flags
        .get("--max-bitrate")
        .map(|v| number(v, "maximum bitrate"))
        .transpose()?;
    let buffer = flags
        .get("--buffer-size")
        .map(|v| number(v, "buffer size"))
        .transpose()?;
    let mode = flags
        .get("--rate")
        .map(String::as_str)
        .unwrap_or(if flags.contains_key("--crf") {
            "crf"
        } else {
            "auto"
        });
    if (matches!(mode, "crf" | "cq") && (bitrate.is_some() || max.is_some() || buffer.is_some()))
        || (mode == "cbr" && max.is_some())
        || (!matches!(mode, "crf" | "cq") && flags.contains_key("--crf"))
    {
        return Err("conflicting rate-control options".into());
    }
    options.custom.rate = match mode {
        "auto" if bitrate.is_none() && max.is_none() && buffer.is_none() => None,
        "crf" | "cq" => Some(RateControl::Quality(
            u32::try_from(
                flags
                    .get("--crf")
                    .map(|v| number(v, "quality"))
                    .transpose()?
                    .unwrap_or(20),
            )
            .map_err(|_| "quality too large")?,
        )),
        "cbr" => {
            let bitrate = bitrate.ok_or("CBR requires --bitrate")?;
            Some(RateControl::Cbr {
                bitrate,
                buffer: buffer.unwrap_or(bitrate.saturating_mul(2)),
            })
        }
        "vbr" => {
            let average = bitrate.ok_or("VBR requires --bitrate")?;
            let max = max.ok_or("VBR requires --max-bitrate")?;
            Some(RateControl::Vbr {
                average,
                max,
                buffer: buffer.unwrap_or(max.saturating_mul(2)),
            })
        }
        _ => {
            return Err(
                "rate must be auto, crf, cq, cbr or vbr; bitrate needs an explicit mode".into(),
            );
        }
    };
    if let Some(value) = flags.get("--audio-bitrate") {
        options.custom.audio_bitrate = number(value, "audio bitrate")?;
    }
    options.hardware = !flags.contains_key("--software");
    options.chapters = !flags.contains_key("--no-chapters");
    options.mark_synthetic = !flags.contains_key("--no-ai-marking");
    options.fast_start |= flags.contains_key("--fast-start");
    if flags.contains_key("--two-pass") {
        options.custom.passes = PassMode::Two;
    }
    options.range = super::range::parse(
        flags.get("--start-ticks").map(String::as_str),
        flags.get("--end-ticks").map(String::as_str),
    )?;
    Ok(ExportArgs {
        delivery,
        project,
        output,
        options,
    })
}
