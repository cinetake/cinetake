use super::*;
use ct_app::export_presets::ExportOptions;
use std::collections::BTreeMap;

pub const SOFT_TEXT: &str =
    "VISIBLE α Б\n<b>literal</b> & \"quote\" <unknown> </script></template>";
const IMPORTED: &str = "<b>VISIBLE α Б</b>\n&lt;b&gt;literal&lt;/b&gt; &amp; &quot;quote&quot; <unknown> </script></template>";

pub fn caption_project() -> Project {
    let mut p = super::super::fixture::project();
    p.settings.canvas = [320, 180];
    p.timeline.captions = Default::default();
    for (start, end, text) in [
        (0, 500, "touching left"),
        (250, 1000, "ROOT"),
        (1000, 2000, IMPORTED),
        (1750, 2250, "OVERLAP"),
        (3000, 3750, "RIGHT"),
        (3500, 4000, "touching end"),
    ] {
        p.timeline.captions.add(ms(start), ms(end), text.into());
    }
    for cue in &mut p.timeline.captions.cues {
        cue.style.text.size = 22.0;
        cue.style.text.padding = 2.0;
        cue.style.margin = 5.0;
    }
    let group = p.timeline.tracks[1]
        .clips
        .iter_mut()
        .find_map(|clip| {
            if let ClipSource::Group(group) = &mut clip.source {
                Some(group)
            } else {
                None
            }
        })
        .unwrap();
    group
        .timeline
        .captions
        .add(ms(2000), ms(4000), "CHILD".into());
    let mut frozen = Timeline::with_tracks(1);
    frozen
        .insert_clip(
            0,
            Clip::new(
                ms(0),
                ms(1000),
                ClipSource::Color([14, 25, 36, 255]),
                ms(0),
                None,
            ),
        )
        .unwrap();
    frozen.captions.add(ms(500), ms(700), "FROZEN".into());
    frozen
        .captions
        .add(ms(0), ms(600), "exclusive frozen end".into());
    let mut wrapper = Clip::new(
        ms(3000),
        ms(500),
        ClipSource::Group(Box::new(Group::new(frozen))),
        ms(600),
        Some(ms(1000)),
    );
    wrapper.speed = Speed::STILL;
    p.timeline.insert_clip(1, wrapper).unwrap();
    p.timeline.validate().unwrap();
    p
}

pub fn caption_options() -> ExportOptions {
    let mut out = super::super::fixture::options();
    out.exact_size = Some([320, 180]);
    out.captions = CaptionExport::Soft;
    out
}

pub fn expected_range() -> Vec<(f64, f64, &'static str)> {
    vec![
        (0.0, 0.5, "ROOT"),
        (0.5, 1.5, SOFT_TEXT),
        (1.0, 2.0, "CHILD"),
        (1.25, 1.75, "OVERLAP"),
        (2.5, 3.0, "FROZEN"),
        (2.5, 3.0, "RIGHT"),
    ]
}

pub fn expected_whole() -> Vec<(f64, f64, &'static str)> {
    vec![
        (0.0, 0.5, "touching left"),
        (0.25, 1.0, "ROOT"),
        (1.0, 2.0, SOFT_TEXT),
        (1.5, 2.5, "CHILD"),
        (1.75, 2.25, "OVERLAP"),
        (3.0, 3.5, "FROZEN"),
        (3.0, 3.75, "RIGHT"),
        (3.5, 4.0, "touching end"),
    ]
}

pub fn package(directory: &Path, language: Language) -> BTreeMap<String, Vec<u8>> {
    std::fs::create_dir(directory).unwrap();
    let path = directory.join("package.zip");
    let p = caption_project();
    let job = html_export::build_job(&p, &caption_options(), path.clone(), TITLE, language)
        .expect("HTML delivery accepts explicitly selected Soft captions");
    html_export::export_new_file(&p, &job, &AtomicBool::new(false), |_| {}).unwrap();
    super::super::fixture::extract(&path, directory)
}

pub fn assert_document(html: &str, expected: &[(f64, f64, &str)]) {
    assert!(html.contains("id=\"caption-cues\""));
    assert!(html.contains("id=\"captions-toggle\""));
    assert_eq!(html.matches("data-caption-start=").count(), expected.len());
    let mut rest = html;
    for &(start, end, text) in expected {
        let escaped = text
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&#39;");
        let literal =
            format!("data-caption-start=\"{start}\" data-caption-end=\"{end}\">{escaped}</span>");
        let found = rest
            .find(&literal)
            .unwrap_or_else(|| panic!("missing canonical cue {start}..{end}: {text:?}"));
        rest = &rest[found + literal.len()..];
    }
    assert!(!html.contains("<unknown>"));
    assert!(!html.contains("exclusive frozen end"));
}

pub fn assert_no_subtitle(path: &Path) {
    let output = Command::new(ffmpeg_tools::tool("ffprobe"))
        .args(["-v", "error", "-show_streams", "-of", "json"])
        .arg(path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let data: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let streams = data["streams"].as_array().unwrap();
    assert_eq!(
        streams
            .iter()
            .filter(|s| s["codec_type"] == "video")
            .count(),
        1
    );
    assert!(
        streams.iter().all(|s| s["codec_type"] != "subtitle"),
        "browser captions must not leave an inner subtitle stream"
    );
}
