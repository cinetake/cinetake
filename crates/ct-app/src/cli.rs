//! Command line: `cinetake export <project> <output> [options]` renders without UI.

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use ct_model::Project;

use crate::export_delivery::{self, Delivery, Progress};
use crate::export_presets::{ExportOptions, validate_destination};

pub const USAGE: &str = "\
Usage:
  cinetake [PROJECT]                     open the editor (optionally with a project)
  cinetake export PROJECT OUTPUT [OPTIONS]
  cinetake-cli export PROJECT OUTPUT [OPTIONS]   (console version for scripts)

Export options:
  --delivery file|html|scorm12  file, HTML5 ZIP or SCORM 1.2 ZIP (default: file)
  --format mp4|mkv|hevc|av1|webm|prores|gif|m4a|mp3|wav|flac (legacy aliases)
  --preset project|1080p|4k|720p|vertical|web|archive
  --container mp4|mkv|mov|webm|avi|gif|m4a|mp3|wav|flac|ogg
  --video h264|hevc|av1|vp9|prores|dnxhr|none
  --audio aac|opus|mp3|flac|pcm|none
  --resolution WIDTHxHEIGHT  exact even dimensions; defaults to contain
  --fit contain|cover|stretch
  --rate auto|crf|cq|cbr|vbr --crf N
  --bitrate N --max-bitrate N --buffer-size N (bits/second; buffer in bits)
  --audio-bitrate N --two-pass (software VBR only) --fast-start (MP4/MOV)
  --quality best|high|medium|small                    (default: high)
  --size N          shorter side in pixels, e.g. 1080 (default: project size)
  --fps N           integer, decimal or rational, e.g. 30000/1001
  --start-ticks N --end-ticks N  paired nonnegative ticks, start < end <= content end
                              (705600000 ticks/second; exact integer bounds)
  --software        do not use hardware encoders
  --no-chapters     do not write markers as chapters
  --no-ai-marking   do not say in the file that it contains AI-generated content
                    (the marking is written by default where the project's media
                    state it; switching it off changes the metadata only)
  --captions off|burn|soft|ass  (default: burn; ass requires MKV)
";

/// Parsed `export` arguments.
#[derive(Debug, PartialEq)]
pub struct ExportArgs {
    pub delivery: Delivery,
    pub project: PathBuf,
    pub output: PathBuf,
    pub options: ExportOptions,
}

mod export_args;
mod export_notice;
mod range;
pub mod word_timing;
pub use export_args::parse_export_args;

/// Runs `cinetake export …`; returns the process exit code.
pub fn run_export(args: &[String]) -> i32 {
    let parsed = match parse_export_args(args) {
        Ok(p) => p,
        Err(err) => {
            eprintln!("error: {err}\n\n{USAGE}");
            return 2;
        }
    };
    let project = match Project::load(&parsed.project) {
        Ok(p) => p,
        Err(err) => {
            eprintln!("error: cannot open {}: {err}", parsed.project.display());
            return 1;
        }
    };
    if let Err(error) = range::validate(&project, parsed.options.range) {
        eprintln!("error: {error}");
        return 2;
    }
    for id in project.missing_media() {
        if let Some(m) = project.media(id) {
            eprintln!("warning: missing media file {}", m.path.display());
        }
    }
    for path in project.missing_effect_files() {
        eprintln!(
            "warning: missing effect file {} (the export leaves its effect out)",
            path.display()
        );
    }
    let title = parsed
        .project
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy();
    let prepared = match validate_destination(&project, Some(&parsed.project), &parsed.output)
        .map_err(|error| error.localized())
        .and_then(|()| {
            export_delivery::build(
                &project,
                &parsed.options,
                parsed.delivery,
                parsed.output.clone(),
                &title,
                ct_i18n::language(),
            )
        }) {
        Ok(job) => job,
        Err(error) => {
            eprintln!("error: {error}");
            return 2;
        }
    };
    let job = prepared.render_job();
    // What the file will say about synthetic media in it, before it is written.
    let outlook = crate::export_marking::Outlook::of(&project, job);
    for said in outlook.said() {
        let text = outlook.words(said);
        if said.is_warning() {
            eprintln!("warning: {text}");
        } else {
            println!("{text}");
        }
    }
    println!(
        "Exporting {} → {} ({}×{}, {} fps)",
        parsed.project.display(),
        parsed.output.display(),
        job.size[0],
        job.size[1],
        job.frame_rate.label()
    );
    let cancel = AtomicBool::new(false);
    let mut last_percent = u32::MAX;
    let result = export_notice::run(
        &project,
        job,
        &cancel,
        &mut |p| {
            let percent = (p.fraction() * 100.0) as u32;
            if percent != last_percent {
                last_percent = percent;
                let eta = p
                    .remaining()
                    .map(|d| format!(" – {}:{:02} left", d.as_secs() / 60, d.as_secs() % 60))
                    .unwrap_or_default();
                print!("\r  {percent:3} %  ({}/{}){eta}    ", p.done, p.total);
                let _ = std::io::stdout().flush();
            }
        },
        |message| eprintln!("{message}"),
        |project, _job, cancel, progress| {
            // Masks are computed in the editor; a project that needs them is refused.
            let no_masks = ct_engine::background_masks::BackgroundMasks::none();
            export_delivery::run(project, &prepared, &no_masks, cancel, |value| match value {
                Progress::Rendering(value) => progress(value),
                Progress::Packaging {
                    completed_bytes,
                    total_bytes,
                } => {
                    let percent = if total_bytes == 0 {
                        0.0
                    } else {
                        completed_bytes as f64 / total_bytes as f64 * 100.0
                    };
                    print!(
                        "\r  {} {percent:3.0}%    ",
                        ct_i18n::tr("export-html-packaging")
                    );
                    let _ = std::io::stdout().flush();
                }
                Progress::Publishing => {
                    print!("\r  {}    ", ct_i18n::tr("export-html-publishing"));
                    let _ = std::io::stdout().flush();
                }
            })
        },
    );
    println!();
    match result {
        Ok(()) => {
            println!("Done: {}", parsed.output.display());
            0
        }
        Err(err) => {
            eprintln!("error: {err}");
            1
        }
    }
}

/// Shows console output when started from a terminal (release builds are GUI apps).
pub fn attach_console() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
        // SAFETY: plain Win32 call without pointers; failure (no parent console) is harmless.
        unsafe {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export_presets::{Format, Quality};
    use ct_model::FrameRate;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn format_from_extension_and_options() {
        let a = parse_export_args(&args(
            "p.ctproj out.webm --quality small --size 720 --fps 25 --software",
        ))
        .unwrap();
        assert_eq!(a.options.format, Format::WebmVp9);
        assert_eq!(a.options.quality, Quality::Small);
        assert_eq!(a.options.short_side, Some(720));
        assert_eq!(a.options.frame_rate, Some(FrameRate::FPS_25));
        assert!(!a.options.hardware);
        assert_eq!(a.output, PathBuf::from("out.webm"));
    }

    #[test]
    fn explicit_format_and_errors() {
        let a = parse_export_args(&args("p.ctproj out.mkv --format hevc")).unwrap();
        assert_eq!(a.options.format, Format::Mp4Hevc);
        assert!(parse_export_args(&args("p.ctproj out.xyz")).is_err());
        assert!(parse_export_args(&args("p.ctproj")).is_err());
        assert!(parse_export_args(&args("p.ctproj out.mp4 --fps 0")).is_err());
        assert!(parse_export_args(&args("p.ctproj out.mp4 --bogus")).is_err());
        assert!(parse_export_args(&args("p.ctproj out.mp4 --size")).is_err());
    }

    #[test]
    fn captions_and_matroska_options() {
        let a = parse_export_args(&args("p.ctproj out.mkv --captions ass")).unwrap();
        assert_eq!(a.options.format, Format::MkvH264);
        assert_eq!(a.options.captions, ct_engine::captions::CaptionExport::Ass);
        assert!(parse_export_args(&args("p.ctproj out.mp4 --captions typo")).is_err());
    }
}
