//! Explicit stable render identity; no Debug formatting or blanket field removal.
use super::*;
use ct_engine::export::OutputFit;
use ct_media::RateControl;
use serde_json::{Value, json};

pub(super) fn encode(
    project_json: &str,
    job: &ExportJob,
    language: Language,
    environment: &RenderEnvironment,
    chapters: &[Chapter],
) -> io::Result<Vec<u8>> {
    let project = project_value(project_json)?;
    let ExportKind::Video {
        encoder,
        rate,
        preset,
        keyframe_interval,
        audio: Some(audio),
        passes: PassMode::Single,
        software_fallback: None,
    } = &job.kind
    else {
        return Err(invalid("invalid captured profile"));
    };
    let rate = match rate {
        RateControl::Quality(v) => json!({"kind":"quality","value":v}),
        RateControl::Bitrate { average, max } => {
            json!({"kind":"bitrate","average":average,"max":max})
        }
        RateControl::Cbr { bitrate, buffer } => {
            json!({"kind":"cbr","bitrate":bitrate,"buffer":buffer})
        }
        RateControl::Vbr {
            average,
            max,
            buffer,
        } => json!({"kind":"vbr","average":average,"max":max,"buffer":buffer}),
    };
    let mut value = json!({
        "identity_version":1,"project":project,
        "renderer":environment.renderer,"font_environment":environment.fonts.identity,
        "chapter_language":language.code(),
        "chapters":chapters.iter().map(|c|json!({"start":c.start.ticks(),"end":c.end.ticks(),"title":c.title})).collect::<Vec<_>>(),
        "render":{
            "range":[job.range.0.ticks(),job.range.1.ticks()],"size":job.size,
            "frame_rate":{"num":job.frame_rate.num,"den":job.frame_rate.den},
            "fit":match job.fit { OutputFit::Contain=>"contain",OutputFit::Cover=>"cover",OutputFit::Stretch=>"stretch" },
            "captions":match job.captions { CaptionExport::Off=>"off",CaptionExport::BurnIn=>"burn",CaptionExport::Soft=>"soft",CaptionExport::Ass=>"ass" },
            "mux":{"container":"mp4","fast_start":job.mux.fast_start,"chapters":job.chapters},
            "video":{"encoder":encoder,"rate":rate,"preset":preset,"keyframe_interval":keyframe_interval,"passes":"single","fallback":null},
            "audio":{"encoder":audio.encoder,"sample_rate":audio.sample_rate,"channels":audio.channels,"bitrate":audio.bitrate}
        }
    });
    // Explicit sorted objects are stable even if another dependency enables
    // serde_json preserve_order; arrays retain their semantic order.
    canonicalize(&mut value);
    serde_json::to_vec(&value).map_err(|e| invalid(e.to_string()))
}

/// Authored take state is distinct from a rendered-artifact identity. Reusing a
/// known past take keeps its original evaluated renderer bytes, even after an
/// application upgrade; this never asserts equivalence with a new render.
pub(super) fn authored_json(project_json: &str) -> io::Result<Vec<u8>> {
    let mut value = project_value(project_json)?;
    canonicalize(&mut value);
    serde_json::to_vec(&value).map_err(|e| invalid(e.to_string()))
}

fn project_value(project_json: &str) -> io::Result<Value> {
    let mut project: Value =
        serde_json::from_str(project_json).map_err(|e| invalid(e.to_string()))?;
    // Reviewed source transcripts do not participate in picture/audio/captions.
    // Also normalize their used-only format bump so adding or correcting analysis
    // cannot invalidate a previously evaluated take or force an identical render.
    if project
        .as_object_mut()
        .ok_or_else(|| invalid("invalid project shape"))?
        .remove("transcripts")
        .is_some()
    {
        let without_analysis: Project =
            serde_json::from_value(project.clone()).map_err(|e| invalid(e.to_string()))?;
        project["version"] = without_analysis.required_version().into();
    }
    // These are the only serialized allocator counters. Real IDs, ordering and
    // authored content remain part of both identities.
    project
        .as_object_mut()
        .ok_or_else(|| invalid("invalid project shape"))?
        .remove("next_media_id");
    strip_timeline(
        project
            .get_mut("timeline")
            .ok_or_else(|| invalid("missing timeline"))?,
    )?;
    Ok(project)
}

fn strip_timeline(value: &mut Value) -> io::Result<()> {
    let map = value
        .as_object_mut()
        .ok_or_else(|| invalid("invalid timeline shape"))?;
    map.remove("next_id");
    let tracks = map
        .get_mut("tracks")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("missing tracks"))?;
    for track in tracks {
        let clips = track
            .get_mut("clips")
            .and_then(Value::as_array_mut)
            .ok_or_else(|| invalid("missing clips"))?;
        for clip in clips {
            if let Some(group) = clip.get_mut("source").and_then(|s| s.get_mut("Group")) {
                strip_timeline(
                    group
                        .get_mut("timeline")
                        .ok_or_else(|| invalid("missing group timeline"))?,
                )?;
            }
        }
    }
    Ok(())
}

fn canonicalize(value: &mut Value) {
    match value {
        Value::Object(map) => {
            let mut entries = std::mem::take(map).into_iter().collect::<Vec<_>>();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            for (key, mut child) in entries {
                canonicalize(&mut child);
                map.insert(key, child);
            }
        }
        Value::Array(items) => {
            for item in items {
                canonicalize(item);
            }
        }
        _ => {}
    }
}
